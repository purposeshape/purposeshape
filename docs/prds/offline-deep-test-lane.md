# PRD — Offline deep-test lane, Part A (reify-local test partition + `offline` role)

**Status:** author-complete, gates passed (2026-07-01). Decompose-ready.
**Slug:** `offline-deep-test-lane` · **Milestone:** version-agnostic verify-pipeline infra (root `docs/prds/`).
**Authoritative design:** `docs/design/offline-deep-test-lane.md` (ratified D1–D5, 2026-06-09).
**Companion baseline:** `docs/notes/warmer-builds-phase0-baseline.md`; `docs/design/warmer-builds-merge-verify.md`.

This PRD is **Part A** of the two-PRD decomposition the design §12 names: the **reify-local,
independently-shippable** slice. Part B (the dark-factory async lane worker + trigger + failure
handling + the gate flip) is a separate PRD owned by dark-factory — see §6.

---

## 0. Scope & consumers (G1)

**What Part A introduces (all mechanisms have a named consumer *within Part A* — no orphan producers):**

| Mechanism | Consumer (in Part A) | Downstream consumer (Part B) |
|---|---|---|
| `heavy` nextest filter expression (single source of truth) | the `offline` role selects it (`+ --run-ignored all`); the gate-exclusion knob negates it | — |
| `DF_VERIFY_ROLE=offline` role in `scripts/verify.sh` | **`scripts/run-offline-deep.sh`** (reify-local one-shot runner) executes it | the DF singleton lane worker invokes `run-offline-deep.sh` |
| `scripts/run-offline-deep.sh` one-shot runner | operator / local timer (manual bridge) | the DF lane worker's `subprocess` entry point |
| thin gate smoke binary (`solver_gate_smoke.rs`) | the merge/task gate runs it (it is outside the `heavy` pattern) | — |
| `REIFY_GATE_EXCLUDE_HEAVY` knob (default **0** = current behavior) | verify.sh gate roles read it; **default keeps the heavy set on the gate** | Part B flips it to `1` (dark-factory-orchestrator.yaml verify env) the moment the lane is live |
| `tests/infra/test_verify_offline_partition.sh` drift-guard | the verify pipeline (infra step) | — |

**User-observable surface (the reify-local leaf signals, G2):**
- `DF_VERIFY_ROLE=offline ./scripts/verify.sh test --print-plan` emits a plan that runs **exactly** the
  `heavy` filter **+ `--run-ignored all`**, at idle scheduling class, single (release) profile.
- `./scripts/run-offline-deep.sh` **executes** that plan (heavy set + ignored convergence studies) off
  the merge hot path — a real, runnable reify-local consumer, not just a printed plan.
- With the default knob (`REIFY_GATE_EXCLUDE_HEAVY` unset/0), the merge/task gate `--print-plan` is
  **unchanged** (heavy set still runs on the gate) **plus** the new thin smoke — i.e. Part A is
  strictly additive; it removes no coverage.
- With `REIFY_GATE_EXCLUDE_HEAVY=1`, the gate `--print-plan` runs `not (heavy)` — proving the flip
  seam works — and the drift-guard asserts the offline set ⊕ gate-smoke set partition the heavy
  universe with **no overlap and no orphan** (nothing runs nowhere).

## 1. Problem & premise (G6 record)

Phase 0 (`docs/notes/warmer-builds-phase0-baseline.md`, measured 2026-06-09 on an idle box) found a
*warm* merge-gate verify ≈ 11 min, of which **~643 s is test-exec that warmth cannot touch** (compile
collapses to ~9 s under the warm worktree; the exec floor does not move). That floor is
**tail-latency-bound**: each nextest pass clears ~11k fast tests in the first ~30–60 s, then spends
60–120 s on a handful of long numeric tests with most cores idle. The long poles are all numeric
(`reify-solver-elastic` `determinism::*` thread-count sweeps — one release test `SLOW [>120 s]` alone
nearly spans the pass; `analytical_validation` P2 + the `#[ignore]`'d convergence studies; `modal_benchmarks`;
`buckling_smoke`; two heavy `reify-eval` OCCT FEA binaries ≈ 113 s + 95 s). They add little
**marginal gate coverage** (a full parallel-tolerance thread sweep / analytical convergence study is
not *delta*-shaped) and the heavy set that runs on the gate **runs in both the debug and release
passes — paid ~twice** (`verify.sh` merge default is `--profile both` → `PROFILES=(debug release)`).

### G6 premise re-check vs HEAD (main @ `0113758b11`, 2026-07-01) — the gate you must not rubber-stamp

The design was written *before* **LPT nextest scheduling landed** (task #4627, `.config/nextest.toml`
priority overrides). LPT reorders the heavy binaries to start first so they overlap the tail, rather
than dangling off it (it was added to keep `tensegrity_t0a`'s >180 s straggler from pushing the
`--include-infra` makespan past the 1800 s wall, esc-4536-63). **Re-validated empirically against
current HEAD — the premise still holds:**

1. **The floor was *measured*, not asserted** (Phase-0 table: ~643 s warm exec floor; "These run in
   **both** debug and release passes (paid ~twice)"). The double-pay is a structural property of
   `--profile both`, which LPT does not touch.
2. **LPT cannot shrink a single test that spans a whole pass.** `default_parallel_tolerance_equivalent_across_thread_counts`
   is `SLOW [>120 s]` and "alone nearly spans the release pass" — starting it at t=0 (LPT) makes the
   makespan ≈ that test's own duration. Ordering is irrelevant to a critical-path singleton.
3. **The LPT overrides target the *same* heavy binaries** (`tensegrity_t0a`, `fea_diagnostics_e2e`,
   `analytical_validation`, `determinism`) — living code-evidence they are *still* the recognized long
   poles post-LPT. The heavy tests, the `#[ignore]`'d convergence studies, and the release-only
   `#[cfg_attr(debug_assertions, ignore)]` modal/buckling gates are all still present and shaped
   exactly as the design describes (verified this session).

**Conclusion:** LPT and the offline lane are **complementary** — LPT optimizes the makespan of what
*stays* on the gate; the offline lane removes the removable floor + the double-pay that LPT cannot.
The PRD is **not dead work**. (A precise warm-gate re-measurement of the exact seconds saved is a
tactical open question — §10 — not a blocker, and is naturally captured by Part A's own drift-guard
plus a Phase-0-style timing once the partition exists.)

## 2. Goal & non-goals

**Goal (Part A).** Ship the reify-local **mechanism** that lets the heavy numeric suite be run
**off the merge hot path** — the `heavy`/`not heavy` test partition, the `DF_VERIFY_ROLE=offline`
role, a thin gate smoke, a one-shot runner, and the off-by-default flip seam — such that:
- nothing changes on the merge gate on landing (strictly additive; `REIFY_GATE_EXCLUDE_HEAVY=0`);
- the heavy set is immediately **runnable off-gate** via `run-offline-deep.sh`;
- Part B can make the gate faster by flipping **one env knob**, immediately and reversibly, the
  instant the async lane is live (wired via a cross-project dependency edge, §6).

**Non-goals (Part A).**
- **Not** the async lane worker, the `on_post_merge` trigger, single-flight/coalescing, dedup'd
  fix-task spawn, or `escalate_info`/`escalate_blocker` staging — **all Part B** (dark-factory).
- **Not** the second persistent warm worktree instantiation — Part B (reuses warmer-builds Phase-1
  machinery).
- **Not** the gate flip itself — Part A ships the *seam* (off-by-default knob); Part B *pulls* it.
- **Not** a lean build profile — deferred (design §8/§10 "optional"), tracked as a follow-up.
- **Never a gate.** The offline lane never blocks a merge (design D1/§11) — but that invariant is
  enforced by Part B's async worker; Part A's role is simply *not wired into* any blocking path.

## 3. The test partition

**Moves to the `heavy` set (run offline, once, in the release profile that matters — `--run-ignored all`):**
`reify-solver-elastic` `determinism` thread-count sweeps; `analytical_validation` (P2 validation **and**
the `#[ignore]`'d `cantilever_faithful_convergence_study` / `cylinder_lame_convergence_study`);
`modal_benchmarks`; the heavy `reify-eval` OCCT FEA binaries (`buckling_smoke`, `tensegrity_t0a`,
`fea_diagnostics_e2e` — the ≈113 s + ≈95 s serial-OCCT poles; exact membership finalized at decompose
against measured timings and the drift-guard).

**Stays on the gate — the thin smoke (a NEW, dedicated, lighter binary):** determinism at **1-vs-2
threads only**, **one** analytical benchmark at **coarse** tolerance, one profile. Enough to catch a
gross regression in the merge delta synchronously; cheap enough to leave on the hot path.

**Mechanism — a nextest *filter*, not `#[ignore]`.** A binary-level nextest filter expression
(auditable; each atom resolves to a real `crates/<pkg>/tests/<bin>.rs` — extends the existing
`tests/infra/test_nextest_slow_priority.sh` "resolve-to-disk" drift-guard pattern). Two views over the
same set, both driven by `scripts/verify.sh`:
- **offline** (`DF_VERIFY_ROLE=offline`): the `heavy` filter **+ `--run-ignored all`** (picks up the
  convergence studies), release profile, idle class.
- **gate** (`task`/`merge`): `not (heavy)` **only when `REIFY_GATE_EXCLUDE_HEAVY=1`**; otherwise the
  gate is unchanged (full set + the new smoke). The smoke runs under `not (heavy)` because it lives in
  a separate binary outside the `heavy` pattern.

A filter keeps the heavy tests **visible and runnable locally** (unlike `#[ignore]`, which hides them)
and **auditable** — the drift-guard lists exactly what is deferred.

## 4. Ratified decisions

**Imported from the design (parent decisions; D2/D4/D5 are Part-B-realized):**

| # | Decision |
|---|---|
| **D1** | **Tier, don't remove.** A thin solver smoke stays on the merge gate; the full matrix moves offline. |
| **D2** | (Part B) Trigger on main-advance; single-flight; always-from-head. |
| **D3** | **Footprint = idle scheduling class (`nice -n 19 ionice -c3`) + `--test-threads=N` cap, off the merge jobserver.** Not a hard 1-CPU pin. |
| **D4** | (Part B) Failure handling = confirmation re-run → dedup → normal `pending` fix task + `escalate_info`; `escalate_blocker` only on stall. |
| **D5** | (Part B) Warm build = dedicated self-warming worktree reusing Phase-1 machinery. |

**Part-A-specific decisions (resolved this session):**

- **DA1 — Part A is strictly additive; the gate flip is deferred to Part B.** Part A lands the
  filter + `offline` role + thin smoke + runner + drift-guard + flip seam. `REIFY_GATE_EXCLUDE_HEAVY`
  defaults to `0`, so the gate keeps running the full heavy set on landing. **Zero coverage change,
  zero coverage gap** — the heavy set never runs *nowhere*. (Chosen over "flip in Part A + accept a
  bounded gap": the whole point of this skill is to not let coverage silently erode while a consumer
  is pending.)
- **DA2 — The flip is an off-by-default env knob, pulled by Part B via a cross-project dep, immediate.**
  `scripts/verify.sh` gate roles read `REIFY_GATE_EXCLUDE_HEAVY` (default `0`). Part B sets it to `1`
  in `dark-factory-orchestrator.yaml`'s verify env the moment the async lane is live — a one-line, immediate,
  reversible config deploy, **not** a reify code change. A real `add_dependency` edge makes Part B's
  `flip-gate-exclude-heavy` task depend on **both** Part A's knob leaf **and** Part B's lane-live leaf,
  so the flip fires exactly when the lane can catch the offline runs (no lingering double-pay, no gap).
- **DA3 — `DF_VERIFY_ROLE=offline` selection & footprint.** Symmetric with `task`/`merge`
  (`verify.sh` role `case`): idle class `nice -n 19 ionice -c3` (SCHED_IDLE, design §6),
  **debug and release** profiles (task 10837; a single release profile before it): the `heavy`
  filter in both, the debug pass without `--run-ignored`, and `--run-ignored all` on the release
  pass only, so the convergence studies stay release-only; **off the merge jobserver**
  (`CARGO_MAKEFLAGS` left unset — the offline role draws from neither the task nor the merge FIFO).
  The role's `--print-plan` is the primary leaf signal. Update the `want task|merge` error message to
  `want task|merge|offline`.
- **DA4 — Binary-level `heavy` filter + dedicated smoke binary + resolve-to-disk drift-guard.** The
  `heavy` set is a binary-level expression (robust vs test-name-regex; each atom must resolve to a
  file on disk). The thin smoke lives in a **new** binary (`crates/reify-solver-elastic/tests/solver_gate_smoke.rs`)
  outside the `heavy` pattern, so no `heavy`-binary membership can accidentally capture it.
- **DA5 — `scripts/land.sh` sets `REIFY_GATE_EXCLUDE_HEAVY=1`; `hooks/pre-merge-commit` does NOT.**
  Resolved by Leo, 2026-08-31 (esc-6485-3, option B), settling what §10 previously carried as an open
  tactical question. `scripts/land.sh` exports the knob alongside its existing `DF_VERIFY_ROLE=merge`,
  so the manual-land gate, which runs as `merge`, excludes heavy members as the orchestrator's merge
  gate does. (The orchestrator sets the knob in `verify_env` for every role it spawns, but it takes
  effect only on the roles DA6 names.) The hook is deliberately left alone: it is the shared gate
  entry point, and a bare local `git merge --no-ff` on `main` is already unsanctioned by CLAUDE.md, so
  the hook keeps the wider coverage.
  **The trade that decided it** was local-land DIAGNOSABILITY over pre-merge-blocking local-land
  COVERAGE. Without the carve-out this path runs `--profile both --scope all` (so `NARROW_ACTIVE=0` and
  the debug `--workspace` pass runs heavy members) under a binding 3600s wall, where the then-12h
  per-test ceiling in `.config/nextest.toml` was unreachable and a heavy hang degraded to a bare
  `timeout` exit 124 naming nothing — the task 4877/4878 zero-attribution shape. Coverage is DEFERRED,
  not deleted: the offline lane's trigger is SHA-based, and a local land bypasses the orchestrator's
  `on_post_merge` notifiee, so it is the lane's poll backstop
  (`git.offline_lane_poll_interval_secs`, 120s, comparing `main`'s tip against the head of the last
  completed run) that picks the commit up — within ~2 minutes — and runs the heavy set there under the
  by-name ceiling.
  **PREMISE CHANGED, ruling untouched (task 7552, 2026-09-22).** The diagnosability half of that trade
  no longer holds as stated: DA6's ceiling is now 2160s, which this path's own 3600s debug wall clears
  by more than the measured time a pass takes to reach a heavy test, so running heavy members here
  would be attributed by name rather than degrading to exit 124. DA5 is a ratified human ruling and task 7552 did not re-open it — its other stated grounds (the
  hook is the shared gate entry point; coverage is deferred by ~2 minutes, not lost) are unaffected, and
  the latency/cost of running the heavy set on every local land was never the zero-attribution argument
  anyway. Recorded here so the next reader does not cite a premise that has since changed. Whether DA5
  is still the right call on its remaining grounds is a question for its owner, not for the task that
  changed the number; §10 carries it as an open question so it is findable from the index of what is
  still open, not only from here.
  **Accepted residual:** a heavy failure on a locally-landed commit yields a fix task rather than
  blocking the land.
  The default is expressed as `${REIFY_GATE_EXCLUDE_HEAVY:-1}`, not a bare `1`: DA5 settles what
  happens when nobody says otherwise, not whether an operator may say otherwise. `REIFY_GATE_EXCLUDE_HEAVY=0
  scripts/land.sh <branch>` still buys full local heavy coverage at the cost of the attribution above.
  Adjacent `DF_VERIFY_ROLE=merge` is genuinely non-negotiable on this path and stays unconditional.
- **DA6 — Three ceiling tiers, and what makes each one safe.** THIS IS THE NORMATIVE COPY of the
  argument; `.config/nextest.toml`, `dark-factory-orchestrator.yaml`, `scripts/land.sh` and the guard tests carry a
  rule and a pointer here, not a restatement. Six copies of one argument is how the claim "no gate path
  runs heavy members" came to be carried, in this file's own words, after it had become false.

  `.config/nextest.toml` sets a per-test `slow-timeout`/`terminate-after` ceiling in three tiers:

  | tier | ceiling | members |
  |---|---|---|
  | default | 1200s | everything with no more specific override |
  | gate-resident | 1800s | `representation_within_assertion` (LPT tier 50); the eval_core reduce gate shards, `sequences::reduce::tests::every_candidate_of_gate_shard_*` (test-scoped, LPT tier 50); the eval_core gate walks, every module named `gate*` of `snapshot_function`, `trial_truth`, `store_validity` and `released_once` (`<family>::gate*`, scoped by module-name prefix, LPT tier 50); merging's two soundness tests, `snapshot_function::merging::tests::merging_is_sound_over_*` (test-scoped by name prefix, LPT tier 50); the must_not_compile trybuild test, `must_not_compile::*` (module-scoped, LPT tier 50) |
  | heavy | 2160s (120s x 18) | every member of `REIFY_HEAVY_NEXTEST_FILTER` |

  `solve_elastic_static_body_e2e` was in the gate-resident tier from task 7339 until task 9910 moved it
  back to the default on post-9858 measurements (`docs/notes/elastic-body-e2e-solver-threading-measurement.md`).

  **Gate-resident members carry an LPT priority** (task 11244). Their start offset is then the build
  plus nextest's test listing and a first-wave slot, not a position in the default-priority queue
  (unprioritised, the reduce shards started about 1430s into the test phase of task 10977's
  remote-laptop run). Assertion K in `tests/infra/test_nextest_slow_priority.sh` requires the priority,
  and `tests/infra/test_verify_role_policy.py` checks each member against the same `O_bound` by the
  reachability rule below, as it does for the heavy members. That `O_bound` covers the offset by inference, not by measurement. The
  remote-laptop debug builds logged in `data/verify-logs` (worst 13m08s = 788s, task 10045, over 20 runs
  from 2026-11-18 to 2026-12-05) are the build term alone, read from ``Finished `test` profile``. They
  are compared with a budget measured on the main host. The listing (about 716 binaries) and the wait
  behind same-tier peers are not in the 788s, and the remaining 291s is expected, not shown, to cover
  them.

  The reduce gate shards joined the tier because the remote-laptop verify host runs them in 880-1200s+,
  against 320-415s on the workstation, and the 1200s default killed 2 of 8 in task 10977's verify and 6
  of 8 in task 11180's. **The 1800s ceiling's margin over that runtime is unmeasured.** 8 of the 16
  shard observations in those two runs are TIMEOUTs censored at about 1200s, so 1800s is under 1.5x the
  slowest shards' real runtime, short of the 3x false-kill floor the heavy tier is held to. If a shard
  comes near the ceiling, add arms to `reduce.rs`'s `gate_shards!` list rather than raising it.
  Assertion K holds the whole tier at one 1800s ceiling, and K-tier keeps that strictly under every
  heavy ceiling (2160s).

  The snapshot-function gate walks joined the tier after task 11554's verify attempt 1 (log under
  `data/verify-logs/11554`, local fallback host, loadavg1 120.4 at test start and 288.1 at end).
  There, `two_cells_one_reading_the_other_walked_as_a_chain` hit TIMEOUT at 1201.3s,
  `_walked_as_requests` passed at 1138.6s and `two_cells_apart_walked_with_budgets` passed at 537.6s,
  all started unprioritised mid-run. On the remote-verify-trial runs of tasks 10571 and 11059 the same
  17 walks took 50.2s and 62.4s at worst, about 205s and 305s summed. The walks are single-threaded, so
  the slowdown is host CPU share, not the in-test oversubscription that task 9910 retired an override
  for. **The 1800s ceiling's margin over the loaded runtime is unmeasured.** The chain walk's loaded
  runtime is censored at about 1201s, so 1800s is under 1.5x it, though about 29x its quiet runs. If
  any walk of the tier comes near the ceiling, shorten or split that walk (its `longest`, or its
  alphabet) rather than raising it. Which walks the tier holds, and how their filters are scoped, is in
  the paragraph on the tier's families below (task 12055).

  Since task 10952 (2026-12-10) the run checks of the skill `eval-core-no-extra-work` are judged
  inside these walks, and cost a walk 1.07 to 1.9 times its CPU. They are held to one rule so that
  this tier's sizing stands: **the run checks may not make a test the slowest of its tier.** Measured
  with main's test binary and the task branch's side by side, each walk alone in its own process, at
  loadavg1 160 to 285: the slowest gate walk, `two_cells_one_reading_the_other_walked_as_a_chain`,
  took 67 CPU-seconds before and 72 after, because it judges the run checks one move short of its
  longest sessions (79 where it judged them throughout); the next, `_walked_as_requests`, went from
  45 to 64; the eighteen walks together from 279 to 379. Eight more walks, of six families added for
  the run checks, are in `snapshot_function::gate_runs::`, and have been in this tier since task
  12055 (the next paragraph). The wider walks follow the same rule: in
  release, each alone, the slowest (`two_cells_one_reading_the_other_walked_as_requests`) took 100
  CPU-seconds before and 107 after, and `two_cells_apart_walked_with_budgets` 75 and 79. Task 11648
  has since walked each of those two in parts, each part judging the run checks as far as the walk
  did (below). Which walks stop short, and how to time one, is in that skill ("What the run checks
  cost").

  **The tier holds the eval_core gate walks by family (task 12055).** Commit 852fd6acf0 (2026-12-10)
  split `snapshot_function/gate.rs` into the sibling modules `gate`, `gate_walk` and `gate_runs`. The
  tier's filter, `^snapshot_function::gate::`, then stopped matching the latter two, and
  `trial_truth::gate` and `store_validity::gate` had never had a block. In review Phase 1 of
  review-20261214T225646, a full-workspace debug nextest on main that also ran the heavy atoms (a
  reviewer's run, not a merge-gate context), `gate_runs::two_shapes_of_one_side_walked_as_requests`
  hit TIMEOUT at 1205.1s, and `trial_truth::gate`'s cells probe and solve walks passed at 982.5s and
  1030.2s. The ten merge-gate-shaped verify logs after the split (`data/verify-logs`, tasks 8561, 8694,
  9751, 11684 twice, 11648, 8830, 8638, 11732 and 5500; 2026-12-10 to 12-14) all passed: the slowest
  `gate_runs` walk of a log took 7.5 to 65.6s, of `trial_truth::gate` 33.6 to 234.2s, and of
  `store_validity::gate` 22.0 to 75.9s, which earlier remote-laptop runs put at 181 to 216s (tasks
  10977, 11180, 8727).

  Each walk was then run alone in its own process, the debug test binary run directly, on base
  0122485a46 at loadavg1 266 to 349 (task 12055's architect, 2026-12-16). In CPU-seconds (user+sys):
  in `gate_runs`, `two_shapes_of_one_side_walked_as_requests` took 17.8 in 1314.9s of wall, past the
  1200s default, which reproduces Phase 1's shape outside nextest;
  `a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain` (which offers Trim since #10573)
  11.9; `two_instances_of_one_solve_walked_as_requests` 6.1; the module's other thirteen tests (its five
  other walks and its eight per-walk witnesses) under 5 each. In
  `gate_walk`, at most 5.5. In `trial_truth::gate`, the guard and call-declaring-a-child walks 11.0
  to 11.9; the two cells walks had used 22 to 28 CPU-seconds by about 970 to 1080s of wall when the
  run was stopped unfinished. In `store_validity::gate`, up to 41.6
  (`a_solve_stored_at_an_instance_is_found_only_where_a_fresh_run_gives_it`), the eighteen then present
  about 308 together. Wall time ran 9 to 80 times CPU time, and `/proc` schedstat on a running walk
  showed its test thread runnable but waiting (14.8s run against 827s of run-queue wait). So, as for
  the 11554 TIMEOUT, the slowdown is host CPU share, and whether a walk reaches a ceiling is not
  decided by its file or by its being cheap: DA6 had left `gate_runs` out as cheap (34 CPU-seconds
  together, the largest 11), which was right about CPU, and one of its walks still timed out.

  The rule: a family's gate walks share one ceiling, whatever file they sit in. Each family's block
  scopes its `test()` clause by a module-name prefix (`test(/^snapshot_function::gate/)`, with no
  trailing `::`), so a split into `gate_*` siblings or `gate/` submodules stays in the tier; the
  prefix cannot match the heavy `<family>_wider::` siblings, because `::gate` must follow the family
  name directly. The K-walks guard in `tests/infra/test_nextest_slow_priority.sh` enumerates, from the
  source tree, every module named `gate*` of every top-level eval_core module that carries a
  `#[test]`, and reds on any that no gate-resident filter covers, so a new family's gate module joins
  the tier in the change that adds it. The residual: a walk moved into a module NOT named `gate*`
  leaves the tier unseen, so a family's gate walks stay in modules named `gate*`.
  `store_validity::gate` joined without having come near the default, because its walks cost the most
  CPU of those newly in the tier; leaving it out until it is seen near 1200s would repeat the argument
  that just failed for `gate_runs`. **The 1800s ceiling's margin over the loaded runtime is unmeasured
  for these walks too.**

  **Merging's soundness tests and the trybuild test joined the tier (task 12607).** Before it both ran
  under the 1200s default. `snapshot_function::merging::tests::merging_is_sound_over_every_gate_walk`,
  the debug test binary run directly on 2026-12-20 at loadavg1 rising from about 90 to 270, took 1237.7s
  of wall and 129.6 CPU-seconds, past the default; its twin `_over_the_narrowed_walks` took 3.7 minutes
  (39.5 CPU-seconds). Both runs predate #11516's dev table (`[profile.dev.package.reify-eval-core]
  opt-level = 1`). Under the table, each alone at loadavg1 near 70 on 2026-12-23, they took 18.4 and 7.4
  CPU-seconds, 25s of wall together (`.claude/skills/eval-core-snapshot-function/SKILL.md`, "The
  soundness test"). The 9 to 80 times wall-to-CPU ratio recorded above for these single-threaded walks
  puts 18.4 CPU-seconds at up to about 1470s of wall (an estimate, not a measurement), so the default
  can still kill it on a loaded host. The two share one ceiling because they are the one soundness
  test, split in two to keep each one's wall time down; the block scopes its `test()` clause by the
  name prefix `merging_is_sound_over_`, so a part split from either stays in the tier while its name
  keeps that prefix. merging.rs's two other tests, which walk nothing or one 3-move walk, are left at
  the default. The trybuild test,
  `must_not_compile::a_body_cannot_wait_in_a_section_or_carry_the_resource_out_but_two_loopholes_compile`,
  hit TIMEOUT [1200.365s] in task 11846's branch verify, attempt 1 (esc-11846-4, lane `_lane-8`, log
  under `data/verify-logs/11846`, 2026-12-25, loadavg1 122 at the start of the test leg and 117 at its
  end). When it was killed, its nested build in `target/tests/trybuild` was still compiling
  third-party crates: reify-eval-core depends on `workspace-feature-union`, so that build covers the
  workspace's third-party closure, and trybuild copies the workspace's `[profile]` tables into it, so
  since #11516 it builds the crate itself at opt-level 1 (the note above the table in `Cargo.toml`). A
  re-run in that lane, in the debugger's session and resuming the partly built nested project, passed
  in 513.26s of test time at loadavg1 about 116. Task 10554 had recorded the same nested build at
  797.7s cold, at loadavg1 about 155 to 308, and 18s warm. The cost is the cold nested build, not the
  programs it compiles. **The 1800s ceiling's margin is unmeasured for both.** The trybuild test's
  loaded runtime is censored at about 1200s, so 1800s is under 1.5x it, short of the 3x false-kill
  floor, as for the shards and the walks above. If one comes near the ceiling, do not raise it. For
  merging, split `every_gate_walk`'s walks across more tests named `merging_is_sound_over_*`, without
  shortening any walk, `LONGEST` length, bound or check (task 12391 forbade weakening them). For the
  trybuild test, keep `target/tests/trybuild` warm in the warm-lane base, or narrow the nested
  project's dependency closure.

  The wider snapshot-function walks, `snapshot_function_wider::*` (the heavy filterset's tenth atom,
  task 11502), are heavy members **measured within the tier's 3x false-kill floor** since tasks 11648
  and 11810 split four of the slowest walks. By the two estimates below, from runs on 2026-12-14 and
  2026-12-15, the slowest test not split, `two_cells_one_reading_the_other_walked_with_edits_alone`,
  is at 508 to 563s, 157 to 212s (22% to 29%) under the floor. Since task 11516 the slowest test not
  split is `a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain`, at about 594s by CPU,
  126s (18%) under it (the paragraph on task 11516, below).
  They are `#[ignore]`d, so of the offline lane's two heavy passes only the
  release one runs them. Task 11502 ran all eighteen in release under nextest in one invocation on the
  main host, twice on 2026-12-10. In the first run, `two_cells_one_reading_the_other_walked_as_requests`
  took 1182.3s and `two_cells_apart_walked_with_budgets` 867.3s, at loadavg1 130.0 before and 181.8
  after. In the second, after five other walks had been lengthened by a move, they took 1043.1s and
  945.8s, at 166.0 before and 183.6 after, and `two_cells_one_reading_the_other_walked_as_a_chain` took
  666.9s. 2160s was 1.8x to 2.5x the first two, short of the floor, and both were above the M = 545.2s
  the ceiling was sized on (below). The walks are single-threaded, and each run had about 0.3 to 0.4
  core in all (362 to 403 CPU-seconds over 17.5 to 20 minutes of wall). Alone in release on
  2026-12-08, the requests walk took about 46 CPU-seconds.

  Task 11648 then split those two walks by the demand their first move opens (`GateWalk::opening`):
  the requests walk into four tests and the budgets walk into three, each part judging the run checks
  as far as the walk did. Why the parts lose nothing is in "Run it" of
  `.claude/skills/eval-core-snapshot-function/SKILL.md`. In one release nextest invocation of all 31
  wider tests on the main host on 2026-12-13, at loadavg1 174.5 before and 148.8 after, every test
  passed, the slowest in 415.7s (`two_cells_one_reading_the_other_walked_as_a_chain`, not split). Each
  of the seven new tests took 243 to 245s. That run had about 1.3 cores (533 CPU-seconds over 7.0
  minutes), more than task 11502's, so the seven are also held to an estimate scaled from task 11502's
  worst whole-walk run. Each requests test walks a quarter of its walk's 140,393 sessions, and the
  largest budgets test (`_opening_x_and_y`) 0.338 of its walk's 114,742. Share x worst whole-walk wall
  x the run checks' CPU ratio gives 0.25 x 1182.3s x 107/100 = 316s and 0.338 x 945.8s x 79/75 =
  336s. These are estimates, not measurements, and both are under 720s. So each of the seven is within
  the floor, and no ruling on a shortfall is needed. The same estimate for the slowest test not split,
  `two_cells_one_reading_the_other_walked_as_a_chain`, is 666.9s from task 11502's second run x 72/67
  = 717s. Its own run checks' CPU ratio was not measured, so 72/67 is its gate twin's (the
  `eval-core-no-extra-work` skill, "What the run checks cost"). 717s is under 720s by 0.5%, where the
  seven leave more than half the floor unused.

  Task 11810 ran all 41 wider tests, task 11513's ten among them, in one release nextest invocation on
  the main host on 2026-12-15, at loadavg1 128.2 before and 130.4 after. Every test passed. The chain
  walk took 190.1s, `a_ring_that_an_input_opens_walked_as_requests` 175.1s, and
  `two_cells_one_reading_the_other_walked_with_edits_alone` (task 11513, below), in the same
  invocation, 134.7s. That run had about 3.4 cores (858 CPU-seconds over 4.2 minutes, cargo
  included), far more than task 11502's, so its walls are not loaded walls: each estimate below scales
  a test's wall in that run by the chain walk's, as the estimate above does.

  Since the 717s anchor was set, two more observations are judged in every session: P9, what an answer
  read (#10576), and P10, the store's size is a recount (#10573). Measured alone in release as on
  2026-12-14 (below), each test in its own process with the test binary run directly and the two
  started together, at loadavg1 76.9 to 77.0 before and 82.7 to 93.5 after, the chain walk took 53.8
  CPU-seconds against 56.4 and 56.5 then, a ratio r of 0.95, and the edits-alone walk 38.7 against
  39.9 (0.97). So the anchor is A = 717s x max(1, r) = 717s, and every estimate below scales from A.
  A ratio under 1 does not lower it, because CPU-seconds on this host vary by a tenth or more with
  load. P9 and P10 are the kind of run-check increase the paragraph on the run checks above warns of,
  and one has already happened since the anchor was set: on these two walks it cost nothing that shows
  above load noise. The next need not be free.

  By that anchor the chain walk was at 717s, 0.4% under the floor, and the ring requests walk at
  717s x 175.1/190.1 = 660s, 8% under it. A run-check increase like T9's (1.07 to 1.9 times a walk's
  CPU) would put either over the floor. So task 11810 split both by the demand their first move opens
  (`GateWalk::opening`): the chain walk into three tests ([x], [y], [x, y]) and the ring requests walk
  into four ([p], [q], [p, q], []). Each part judges the run checks as far as its walk did: the
  chain's one move short of its longest sessions, the ring's throughout. Each walk's gate twin holds
  its required counts ("Run it" of the snapshot-function skill), and each walk's list of the demands
  its first move opens (`AS_A_CHAIN_OPENED_FIRST`, `RING_AS_REQUESTS_OPENED_FIRST`) sits beside its
  gate walk in `gate.rs`, held to it by a merge-gate test.

  In one release nextest invocation of all 46 wider tests on the main host on 2026-12-15, at loadavg1
  67.3 before and 87.1 after, every test passed, the slowest in 112.8s
  (`two_cells_apart_walked_with_budgets_opening_y`). That run had about 4.4 cores (880 CPU-seconds over
  3.3 minutes, cargo included). Each chain test walks 19,598 sessions, a third of the walk's 58,795
  (the three sum to all but its session of no move): 717s / 3 = 239s by the estimate, and 84.9 to
  88.0s measured. Each ring test walks 13,642 sessions, a quarter of the walk's 54,569: 0.25 x 717s x
  175.1/190.1 = 165s by the estimate, and 70.4 to 73.2s measured. Every estimate is under 600s and
  every measured wall under 720s. The estimates of all fourteen split tests, task 11648's seven and
  these seven, scale by session share. A share ignores the per-walk memos each part rebuilds
  (`Meaning` with its `Fresh` answers, the `Oracle` that R0 judges once per walk, and `Replays`), so
  a part costs somewhat more than its share, and its estimate is low by that much.

  Task 11513's ten wider tests were not in task 11648's run. One of them is a second walk not split,
  `two_cells_one_reading_the_other_walked_with_edits_alone`, which `GateWalk::opening` cannot split:
  after its setup its first moves include edits, ends and forgets, not only opens. On 2026-12-14 it
  was run in release beside the chain walk, each test in its own process with the test binary run
  directly, both started together. One move longer, it took 374.7s of wall and 83.1 CPU-seconds
  against the chain walk's 294.8s and 56.4, at loadavg1 115.4 before and 216.8 after. The same
  estimate gives 717s x 374.7/294.8 = 911s (CPU ratio 1.47), over the floor. Judging its run checks
  one move short of its longest sessions (`GateWalk::runs_judged_one_move_shorter`) still gave 810s
  (466.2s against 412.9s, loadavg1 186.9 before and 165.8 after; CPU ratio 1.16). So its wider test
  now walks the gate walk one move longer in at most three snapshots, where the gate's alphabet
  allows four, and judges the run checks throughout: 33,221 sessions of the 60,531, with every count
  its gate walk requires still reached. It leaves out the sessions that make a fourth snapshot. The
  gate walk plays those of up to three moves, and those of four, one move past the gate, no test
  walks. Measured the same way, at loadavg1 215.5 before and 106.1 after, it took 184.6s and 39.9
  CPU-seconds against the chain walk's 235.1s and 56.5: 717s x 184.6/235.1 = 563s (CPU ratio 0.71),
  within the floor. In task 11810's nextest invocation of all 41 wider tests (above) it took 134.7s
  beside the chain walk's 190.1s: A x 134.7/190.1 = 508s. Since task 11810 split the chain and ring
  requests walks, it is the slowest test not split, at 508 to 563s by the two runs on record. The
  563s is from the more loaded run of 2026-12-14; the 508s is from the same nextest invocation as the
  chain walk, at about 3.4 cores, whose walls are not loaded walls. A run-check increase of 720/563
  to 720/508 = 1.28 to 1.42 times its CPU would put it over the floor, inside T9's 1.07 to 1.9. One
  at T9's median, 1.4, puts it at 711 to 788s: under the floor by the lower estimate, over it by the
  higher. The next, `a_measure_over_a_shape_walked_as_requests`, is at 461s by the 41-test run
  (factor 1.56). In the 46-test run the measure-requests walk took 112.5s and the edits-alone walk
  106.7s, so there the measure-requests walk was the slower, and which of the two is the slowest test
  not split is within run-to-run noise.

  These runs were made from a task agent's session. The lane runs its heavy passes under
  `nice -n 19 ionice -c3` (`DF_VERIFY_ROLE=offline scripts/verify.sh test --scope all --print-plan`),
  so the runs measured the walks and not the lane: no runtime in the lane itself has been measured
  yet. If a wider test's measured wall, or its estimate (above, or by CPU as below), comes over the
  3x floor (720s), narrow or split it (its extension in `snapshot_function_wider.rs`, its alphabet, or its parts
  by `GateWalk::opening`). Do not raise the ceiling. The change that makes a wider test slower owns
  this: a longer walk, a wider alphabet, a new wider twin, a new run check or a new observation such as
  P9 or P10 re-estimates the slowest tests not split, and splits or narrows one that comes over the
  floor within that change, as task 11810 did for the walk DA6 had named next to split. The
  wall-ratio estimate cannot be re-applied as it stands, because the chain walk it scales by is now
  walked in parts: no run has the whole walk's wall, and neither one part nor the three summed stands
  in for it (in the 46-test run they would put the edits-alone walk at 717s x 106.7/88.0 = 869s and
  717s x 106.7/258.1 = 297s). So the change re-estimates by CPU, as the re-anchor above did. It runs
  the two slowest tests not split, the edits-alone and measure-requests walks, alone in release, each
  in its own process with the test binary run directly, on the tree before the change and after it,
  and scales each one's estimate above (508 to 563s, and 461s) by its CPU ratio, after over before.
  CPU-seconds vary by a tenth or more with load, so the two runs are best made side by side. A
  recorded figure can stand in for the before run, as 2026-12-14's did for the re-anchor: the
  edits-alone walk's is 38.7 CPU-seconds (2026-12-15), and the measure-requests walk has none yet.

  **Task 11516 (2026-12-20 to 2026-12-23) cut the gate's CPU, then spent part of the cut on length.**
  The root `Cargo.toml` gives reify-eval-core its own dev table (`[profile.dev.package.reify-eval-core]`,
  opt-level 1, debug assertions and overflow checks on; Leo's ruling of esc-11516-3). Measured on
  2026-12-20, all four builds side by side at loadavg1 169 before and 190 to 211 after, with merging off
  and the walks at their old lengths, the `snapshot_function::` filter took 865.6 CPU-seconds at opt-level
  0 and 200.1 at opt-level 1 (157.0 at 2, 150.9 at 3; 1 was chosen by the least filter plus compile CPU).
  With the table in, every walk but the trim walk merges on the core's state fingerprint, and every gate
  walk is one move longer. Measured at the task's rebased tip on 2026-12-23, the debug test binary run
  directly, the filter took 502.6 CPU-seconds and 109s of wall at loadavg1 62 to 50, against B_gate =
  868.6, the task's baseline (opt-level 0, merging off, walks unlengthened). Each gate walk alone
  (step-17, 2026-12-21, before the task's rebase onto main 915725e8b48), the largest was
  `two_cells_one_reading_the_other_walked_as_requests` at 58.3 CPU-seconds, against C_gate = 111.43,
  the slowest gate walk's CPU before the task (`two_cells_one_reading_the_other_walked_as_a_chain`, now
  49.7); the 68 tests of `gate` and `gate_runs` took 528.3 together. So no snapshot-function gate walk of
  the 1800s tier costs more CPU than the slowest did before the task. Its wall under load stays
  unmeasured, as above.

  The wider walks were fitted to B_wider = 924.66 CPU-seconds, the wider file's release CPU before the
  task, and to a per-test bound of 66.40 CPU-seconds: the 720s floor re-estimated by CPU from the
  edits-alone anchor, 720 / 563 x 51.92, its CPU at the shape logged then. Nine wider tests were removed and
  the budgets walk's part opening `[x]` re-split by budget (task 11516's step-18; the list and the
  reasons are in the `eval-core-snapshot-function` skill, "Families and walks"). At the rebased tip on
  2026-12-23, in release, each of the 45 wider tests alone (six at a time, loadavg1 42 to 131):
  814.7 CPU-seconds in all; the slowest in wall and the most expensive in CPU,
  `two_cells_one_reading_the_other_walked_as_requests_opening_y` (a part), 183.9s and 63.7; the slowest
  not split, `a_solve_beside_a_cell_an_edit_leaves_as_it_was_walked_as_a_chain`, 63.3s and 54.8. By CPU
  from the anchor, these are 563s x 63.7/51.92 = 691s and 563s x 54.8/51.92 = 594s, both under the 720s
  floor, the first by 4%. As prescribed above, the edits-alone walk, still not split, ran alone at 38.8
  CPU-seconds against its 38.7 of 2026-12-15: ratio 1.00, so its 508 to 563s stands. The measure-requests
  walk is removed. The whole file alone took 953.4 CPU-seconds at loadavg1 46 to 67, over B_wider. Run
  side by side with the file built from the task's tree before that rebase, at loadavg1 near 90, the tip
  took 1.057 times its CPU (1,056.7 against 999.4), and that tree's own run at loadavg1 25 to 38
  (808.05 plus 10.90 for the twins, 2026-12-21 and 2026-12-22) scales to about 866. So the tree accounts
  for about 6% of the growth (it plays 4.2% more sessions), which by that scaling leaves the file near
  866, under B_wider; the rest of the excess is the host's load. No run of the final tip was made at a
  low load: after the task's review amendments, which change no walk's length, alphabet or merging, the
  file alone through `cargo test --release` took 1,085.2 CPU-seconds and 1,097 s of wall time at
  loadavg1 69 rising to 141 (2026-12-23), every test passing. The two release twins of the soundness test, added by the
  same task, took 8.5 and 3.2 CPU-seconds alone. So the two slowest tests not split, which the next
  change that makes a wider test slower re-estimates by CPU as above, are now the solve-beside-a-cell
  chain (594s; its 54.8 CPU-seconds of 2026-12-23 stand in for the before run) and the edits-alone
  walk (508 to 563s; 38.8).
  Task 12070 restored its siblings walk's wider test on 2026-12-24, narrowed to end only the oldest
  request with three live at most: 15.2 CPU-seconds by CPU from the edits-alone anchor run beside it
  (17.45 x 38.8 / 44.64) against the 66.4 bound, and 563s x 15.2/51.92 = 164s against the 720s
  floor, so the two slowest tests not split stay as named. Run side by side with the file built from
  main 33b4aec90f6 in three sittings (loadavg1 91 to 251), the file scaled to 950.7, 909.1 and 897.9
  against B_wider, 919.2 on average, and without the twin to 909.9, 894.5 and 884.1, the task's
  changes to the core having made the other wider tests play 7.3% more sessions.

  The wider trial-truth walks, `trial_truth_wider::*` (the heavy filterset's eleventh atom, task
  11620), are heavy members **measured within the tier's 3x false-kill floor**. They are `#[ignore]`d,
  so of the offline lane's two heavy passes only the release one runs them. Task 11620 ran all
  seventeen in release under nextest in one invocation on the main host, at nice 10, twice on
  2026-12-10. The first run, at loadavg1 266.9 before and 214.5 after, put six of them over 720s, the
  slowest at 1033.2s. They were narrowed further before the second run, at 198.3 before and 173.0
  after. There the slowest, `a_solve_s_trials_over_cells_over_the_unknowns_are_the_truth_about_the_decided_design`,
  took 162.1s against 720s. A wider walk whose whole extent is over `WIDER_CASES_AT_MOST` cases (6,500)
  is played narrowed (`crates/reify-eval-core/tests/eval_core/trial_truth/extents.rs`). A
  gate-resident unit test of that file holds every wider walk to the budget, so a widened family is
  narrowed rather than coming near the ceiling. The margin rests on host contention as much as on
  cases: in the first run each test's wall time was 35 to 59 times its CPU time, and in a run at
  loadavg1 about 145 about 5 times. As for the snapshot-function walks, these runs measured the walks,
  not the lane under `nice -n 19 ionice -c3`. If a wider walk comes near the ceiling, lower the budget
  or narrow the walk; do not raise the ceiling. Per-test times and cases: "Run it" in
  `.claude/skills/eval-core-trial-truth/SKILL.md`.

  The wider walk of the counts pass, `counts_pass`'s `wider::*` (the heavy filterset's twelfth atom,
  task 11880), is a heavy member **measured far within the tier's 3x false-kill floor**. Its eight
  tests are `#[ignore]`d, so of the offline lane's two heavy passes only the release one runs them.
  Task 11880 ran each alone in release on the main host on 2026-12-21, the test binary run directly
  (through `scripts/canon_run.py exec`, cargo not included), at loadavg1 141 before and 144 after.
  Each took 0.8 to 2.4 CPU-seconds and at most 9.4s of wall time (`through_an_argument_down_to_a_member`),
  11.5 CPU-seconds together, against 720s. A test's cost is one fresh host per combination of its
  designs' values, so it grows with the families and with `Design::widened`; if one comes near the
  floor, narrow `widened` or split the family, and do not raise the ceiling. Task 13060 added a
  sixth design to the `ties` family, which `what_ties_unknowns` walks over six values of one `Int`;
  the eight together then ran in 8.7s of wall time in the dev profile on 2026-12-26, as the test
  harness counts it, and have no new release measurement. Per-test times:
  "Run it" in `.claude/skills/counts-pass-against-trials/SKILL.md`.

  The wider walk of the flat-problem check, `flat_problem`'s `wider::*` (the heavy filterset's
  fourteenth atom, task 12000), is a heavy member **measured far within the tier's 3x false-kill
  floor**. Its seven tests are `#[ignore]`d, so of the offline lane's two heavy passes only the
  release one runs them. Task 12000 ran each of the first six alone in release on the main host on
  2026-12-26, the test binary run directly (through `scripts/canon_run.py exec`, cargo not included),
  at loadavg1 104 before and 97 after. Each took 1.4 to 22.8 CPU-seconds and at most 35.6s of wall
  time (`over_one_two_and_three_unknowns`), 43.6 CPU-seconds together, against 720s. The seventh,
  `through_a_square_root_in_a_conditional_branch` (task 13035), took 2.0 CPU-seconds and 2.3s of
  wall time alone in the dev profile on 2026-12-26, the test binary run the same way at loadavg1
  142; it has no release measurement. A test's cost is one fresh host per combination of its
  designs' values, so it grows with the number of unknowns in a design and with `Design::widened`;
  if one comes near the floor, narrow `widened` or split the family, and do not raise the ceiling.
  Per-test times: "Run it" in `.claude/skills/flat-problem-against-trials/SKILL.md`.

  The wider walk of the check of the reference solver's answers, `solve_answers`'s `wider::*` (the
  heavy filterset's fifteenth atom, task 11881), is a heavy member **measured far within the tier's
  3x false-kill floor**. Its sixteen tests are `#[ignore]`d, so of the offline lane's two heavy
  passes only the release one runs them. Task 11881 ran each alone in release on the main host on
  2026-12-26, through cargo, the build not included, at a loadavg1 of 78 to 187. Each took 6.3 to
  54.0 CPU-seconds and at most 106.5s of wall time (`the_default_where_it_does_not_choose`),
  428.9 CPU-seconds together, against 720s. The check keeps each at or under about 60 CPU-seconds;
  the three nearest are `three_unknowns` (54.0), `nesting_two_levels` (52.8) and
  `nesting_what_the_inner_solve_answers` (49.5). Task 13046 added a seventh case to the
  `shows_nothing` family; `trials_that_show_nothing` alone then took 36.9 CPU-seconds and 50.6s of
  wall time in release on 2026-12-26, through cargo, the build not included, at a loadavg1 of about
  105, so the nearest three are unchanged. Task 13048 added a tenth case to the `ranks` family;
  `ranks` alone then took 24.3 CPU-seconds and 49.2s of wall time in release on 2026-12-26,
  through cargo, the build not included, at a loadavg1 of about 98, so the nearest three are
  still unchanged. Task 13060 added a sixth case to the `default` family's `bounds`, and a 37th
  design to the counts-pass check's families, which `the_sibling_s_designs` walks;
  `the_default_bounds` alone then took 14.3 CPU-seconds and 14.4s of wall time, and
  `the_sibling_s_designs` alone 10.8 CPU-seconds and 10.9s, in release on 2026-12-26, through
  cargo, the build not included, at a loadavg1 of about 25 and 23 (24.9 and 19.2 CPU-seconds in a
  first run on a busier host), so the nearest three are still unchanged. Task 13047 added a fifth
  case to the `default` family's `where_it_does_not_choose`; `the_default_where_it_does_not_choose`
  alone then took 31.1 CPU-seconds and 36.8s of wall time in release on 2026-12-27, through cargo,
  the build not included, at a loadavg1 of 75 to 85, so the nearest three are still unchanged, and
  the sixteen together took 322.2 CPU-seconds and 59.0s of wall time in one run of `wider::`, at a
  loadavg1 of 92 to 135. A test walks its cases as written under every order of
  candidates and of requests (past a bound, the gate's orders of candidates), then with every list
  widened under the gate's orders, so its cost grows with the number of cases, of unknowns in a
  design and of values in a list; if one comes near the floor, walk its family in more groups of
  cases, as the nesting and default families are walked, or narrow the widening, and do not raise
  the ceiling. The binary's four other ignored tests, `disputed::*`, are ignored for gate 11844
  alone, and are outside the atom, so the lane does not run them (task 13046 released an eighth
  into the gate's `shows_nothing` family, task 13048 a seventh into the gate's `ranks` family, task
  13060 a sixth into the gate's `default` family, and task 13047 a fifth into the gate's `default`
  family).
  Per-test times: "Run it" in `.claude/skills/solve-answers-true/SKILL.md`.

  The wider walks of the liveness check, `eventually_answered_wider::*` (the heavy filterset's
  sixteenth atom, task 10948), are heavy members **measured within the tier's 3x false-kill floor**.
  The thirty-two tests are `#[ignore]`d, so of the offline lane's two heavy passes only the release
  one runs them. Task 10948 ran the first thirty-one, each in a process of its own, in release on the
  main host on 2026-12-30, six at a time, through cargo, the build not included, at a loadavg1 of 73
  to 177. Each took 1.2 to 90.8 CPU-seconds and at most 165.4s of wall time
  (`a_call_over_a_section_is_answered_once_a_budget_ends_a_request`), against 720s, and the
  thirty-one took 765 CPU-seconds together. The three that use the most CPU are
  `solves_under_trials_are_answered_once_a_budget_ends_a_request` (90.8),
  `two_solves_alike_are_answered_once_a_budget_ends_a_request` (78.4) and
  `a_solve_read_under_another_s_trials_is_answered_alike` (49.9). Task 13239 added the thirty-second,
  `a_kept_call_let_go_while_it_is_checked_holds_up_no_answer`, and ran it in the same way on
  2026-12-31. With fifty drawn orders of each case it took 640.0s of wall time and 31.3 CPU-seconds
  beside a run of the crate's whole suite, at a loadavg1 of 143 to 161, so it now draws five, which
  leaves it three quarters of its orders. So cut, it took 53.1s and 17.1 CPU-seconds with no other
  test of the task running, at 112 to 115, and 508.2s beside a build of the crate, at 243 to 258. The
  walks over sections cost wall time instead, 3 to 20 times their CPU, because each order waits on
  the resources' threads, and it grows with the load. A test's cost grows with the orders it walks,
  which its extent in
  `crates/reify-eval-core/tests/eval_core/eventually_answered_wider.rs` fixes: a departure more from
  the core's own order multiplied them by up to 10. If one comes near the floor, allow it a departure
  less or draw fewer orders, and do not raise the ceiling.
  Per-test times: "Run it" in `.claude/skills/eval-core-eventually-answered/SKILL.md`.

  **Knock-on for `O_bound`.** Tier 50 now runs the shards ahead of the unprioritised
  `harness_fea_solver_e2e` heavy atoms. Before task 11244 those atoms ran first, because nextest's
  default order puts package `reify-eval` before `reify-eval-core`. They are the latest-starting atoms
  behind `O_bound`, so on `background` its queue term grows by about Σ(shard time) / test-threads,
  roughly 100s on the 32-core main host (an estimate, not a measurement). Tier 50 now also runs the
  snapshot-function gate walks ahead of those atoms. They add roughly Σ(walk time) / test-threads to
  that queue term, about 10s on the main host from the quiet-run sums (also an estimate). Since task
  12055 tier 50 also runs the `gate_runs`, `gate_walk`, `trial_truth::gate` and `store_validity::gate`
  walks ahead of those atoms. Their alone-in-debug CPU sum is about 500 CPU-seconds or more by the
  measurement above (the two cells walks unfinished), which adds roughly 15s of queue term on the
  32-core main host (an estimate, not a measurement). Since task 12607 tier 50 also runs merging's two
  soundness tests and the must_not_compile trybuild test ahead of those atoms. The soundness tests'
  about 26 CPU-seconds add almost nothing to the queue term. The trybuild test holds one nextest slot,
  but a cold nested build runs cargo's own parallel jobs inside it, so the CPU it contends for is not
  captured by the Σ / test-threads estimate (an estimate, not a measurement). The heavy tier's 1440s
  headroom still covers that on paper, but 1078.7s was measured on the earlier schedule. Re-measure `O`
  before relying on it again, or take the structural alternative below, which reduces `O` to the build
  term.

  **What the ceiling buys.** On expiry nextest SIGTERMs the offending test BY NAME. The pass-level
  `timeout` wall in `scripts/verify.sh` does not: it kills the whole nextest process tree as exit 124
  attributing nothing — the task 4877/4878 shape. So a ceiling is only worth having where it is
  REACHABLE. **"Reachable" is NOT "strictly under the wall"**, which is how this document had it and
  is the error corrected below: the wall's clock and the ceiling's clock do not start together, so
  reachability is `binding_wall - ceiling > the time the pass takes to reach the test`.

  **SUPERSEDED (1 of 2), 2026-09-22 (task 7552): the heavy tier was 43200s (12h).** The 12h
  figure is kept visible rather than overwritten, because what changed is not a typo but a decision
  this PRD had already flagged as its own weakest point. DA6 closed by conceding "12h is not a measured
  figure" and naming the measurement ticket as the one that "should be settled BEFORE" the background
  ticket, since "a small enough measured ceiling dissolves the background gap rather than answering it".
  Task 7552 did exactly that, in that order. The paragraphs this replaces are recoverable from git
  (`docs/prds/offline-deep-test-lane.md` @ 8897299ac0, the task-6485 amendment that first collapsed six
  copies of this argument into DA6).

  **SUPERSEDED (2 of 2), same day, same task: the first re-size landed 3240s and the RULE that produced
  it was wrong.** This is the second supersession in one document and the intact trail is the point,
  because the obvious question — why did a *measured* figure need correcting within hours? — has a
  specific answer, and it is not "the measurement was bad".

  **The defect: the 0.9x rule compared two clocks that do not start together.** `scripts/verify.sh`
  emits `timeout --kill-after=60 ${outer_timeout} ... cargo nextest run ...` around what its own comment
  calls "one combined build+execution nextest pass per profile" — that clock starts at PASS start, and
  the BUILD is inside it. nextest's `slow-timeout.terminate-after` clock starts at TEST-PROCESS start.
  A ceiling C is therefore the binding bound only for a test that starts within `W - C` of pass start,
  which at C=3240 and W=3600 is 360 seconds. Two figures already in this repository exceeded that
  before the measurement was taken: `scripts/verify.sh` records **798.9s** as the worst observed
  HEALTHY whole-pass debug completion (cold target, warm sccache, and on a test set that did not yet
  carry today's 8 heavy members), and this task's own notes file records **580s** for the RELEASE,
  heavy-ONLY `--no-run` build — a strictly smaller build than the `--workspace` debug one `background`
  runs. `background` was never reliably reachable at 3240s.

  **What made it survive review.** The wrong rule was the ASSERTED rule:
  `tests/infra/test_nextest_slow_priority.sh` mechanised the same bare `wall > ceiling` comparison, so
  Assertion L reported REACHABLE and stayed green while the config, this PRD and the guard were
  reviewed together. Fixing only the number would have left the rule in place. The predicate moved
  first (`_role_class`, the one helper both the assertions and the fixtures drive), and the number
  followed from it.

  **Which wall binds is a per-role fact**, and it is the joint everything else turns on. A role's
  binding wall is the tighter of the walls for the profiles it forces. `offline` forces `both` (task
  10837; `release` alone before it) and gets the role-scoped 13h wall (46800s) on each; its debug
  pass's start offset is measured in `docs/notes/heavy-test-per-test-duration-measurement.md`, task
  10837 section. `background` forces `both`, so its binding wall is the 60m
  (3600s) debug one — the TIGHTEST wall any heavy-running role imposes, and therefore the one the
  ceiling has to fit under, by the margin the paragraph above defines. `task` and `merge` do not run
  heavy members at all.

  **How 2160s was derived.** Top-down from reachability, with the measurement used as a floor
  VALIDATION rather than as the source of the number. This direction is deliberate: a per-test ceiling
  exists to ATTRIBUTE a hang by name before the pass-level `timeout` fires exit 124 naming nothing, so
  its correctness condition is a relation to the WALL, not to a measurement. A bottom-up figure
  (measured max x some margin) can land anywhere relative to the wall — which is precisely how 43200s
  came to sit 12x above the wall that binds `background`.

  | bound | value | source |
  |---|---|---|
  | upper (reachability) | <= `binding_wall - O_bound` = 3600s - 1078.7s = 2521.3s | wall derived from `scripts/verify.sh`; `O_bound` measured |
  | ~~upper, SUPERSEDED~~ | ~~<= 0.9 x 3600s = 3240s~~ | ~~the two-clock error above: 10% of the wall is not the time the pass takes to reach the test~~ |
  | lower (tier order) | > 1800s gate-resident, > 1200s default | `.config/nextest.toml` |
  | grain | multiple of the 120s `period` | `.config/nextest.toml` |
  | floor (no false kills) | >= 3 x measured per-test max, in EITHER profile | measurement, below |

  `O_bound` = **1078.7s**, the pre-test-start overhead: the seconds from the `cargo nextest run`
  invocation to the LATEST-starting heavy atom's process start, measured on the pass that actually
  binds — `background`'s debug `--workspace` pass. The latest-starting one, not the first, because any
  of the 8 could be the member that hangs. It has two terms and both matter: the combined build the
  outer `timeout` also wraps (544.5s in the worse of two runs), and queue position (a further 534.2s),
  because the LPT `priority = 100/50` overrides cover only 4 of the 8 atoms and the other three start
  several hundred seconds after the first test.

  The window `[max(3 x M, 1800), 2521.3]` is non-empty — `{1920, 2040, 2160, 2280, 2400, 2520}` —
  and C = **2160s** (`terminate-after = 18`).

  **WHY NOT 2520s, THE LARGEST CANDIDATE.** It was taken first, on a rule that said the largest
  candidate always wins: when the false-kill floor and the attribution bound pull against each other
  the floor should win, because a ceiling below a legitimate test's real cost SIGTERMs a healthy test
  and reports it as a timeout — destroying the very signal the ceiling exists to produce — while a
  ceiling too high to be reached merely fails to improve on the pass-level `timeout`. That reasoning
  is sound and still holds **when the two bounds are in conflict**. Here they were not: `3 x M` is
  1635.6s and the reachability bound is 2521.3s, so every candidate in the window already clears the
  floor and the tie-break never applied. Taking the top of the window anyway spent 100% of the derived
  headroom to buy false-kill margin that was not being contested.

  And the headroom is the side that cannot afford it. `3600 - 2520 = 1080` clears the 1078.7s budget
  by 1.3s, and that remainder is the GRAIN STEP, not a safety margin — the leftover under a
  largest-step rule is always in `[0, 120)` and carries no information. All the safety sat in
  `O_bound`, which is a max over N=2 observations on ONE host with a WARM `target/` (run 1 executed
  only 201 compilations), while `scripts/verify.sh` separately records **798.9s** as a worst healthy
  whole-pass debug completion on a COLD target with a SMALLER test set than today's. The build term in
  `O_bound` is therefore known to be under-measured, and the failure it admits is silent: a
  freshly-seeded cold lane exceeds `O`, the hung test is never reached before the 3600s wall fires,
  `background` degrades to the bare exit 124 this task exists to close — and no guard reds, because
  Assertion L pins the literal 1079 and cannot see a real `O` that has drifted.

  `3600 - 2160 = 1440` instead: ~33% margin over the measured budget, at a cost of 4.0x M rather than
  4.6x M against a floor of 3x. Anyone re-tuning should re-measure `O` first — on a cold lane — rather
  than reason about the remainder.

  **The cheap structural alternative, not taken here.** `O_bound`'s 534.2s queue term exists only
  because the LPT `priority` overrides cover 4 of the 8 heavy atoms; giving `buckling_smoke` and the
  two `harness_fea_solver_e2e` filters a priority would start them with the others and collapse `O`
  to a build-time fact alone, roughly halving it. It is deliberately out of scope: `priority` is
  merge-gate SCHEDULING, a different lever from a kill ceiling, and `.config/nextest.toml` records
  that separation at those blocks. It is the first thing to try if `O` is ever re-measured too high.

  **The measurement, in two passes.** The first measured the OFFLINE lane's release invocation —
  lifted from its `--print-plan` output, `--run-ignored all` included — twice, back to back under the
  host's natural contention (loadavg 57-131 on 32 cores). 52 tests, 52 passed both runs, no FAIL and
  no TIMEOUT. **Worst per-test cost, release: 545.0s.**

  The second closed a gap the first left, and it is the reason the floor is now stated "in EITHER
  profile": `[profile.default]`'s overrides govern BOTH profiles while `background` forces
  `--profile both`, so a release-only figure was standing in for a bound it had never been measured
  against — and could have been understating it. Two further full debug `--workspace` runs (loadavg 254 then 82 on 32 cores,
  24690/24690 passing both, exit 0 both) settled it and produced `O_bound` from the same runs.
  **Worst per-test cost, debug: 545.2s — the SAME test, at the same cost.** So the debug profile does
  not move the worst case on this host, and **M = 545.2s**; 2160s clears 3 x M = 1635.6s at 4.0x.
  (`reify-solver-elastic::modal_benchmarks` is `cfg_attr(debug_assertions, ignore)` and does not run in
  debug at all, so 7 of the 8 atoms, 43 tests.)

  Full per-test tables both ways, host state, sccache deltas, method and caveats:
  `docs/notes/heavy-test-per-test-duration-measurement.md`. **N = 2 per profile** — two samples bound a
  worst case observed on one host and are not a distribution; the slowest tests more than doubled
  between runs tracking host load, so contention, not intrinsic cost, is the dominant term in M, and
  cache/`target/` state is the dominant term in `O`.

  **Why 3x and not 4.5x.** 3x is this repo's own PER-TEST precedent: task 7339 put 1800s over a 615s
  worst COMPLETED run under measured contention. `scripts/verify.sh`'s 4.5x idiom is for whole-PASS
  walls absorbing a cold compile and does not transfer here, where a wider ceiling is a COST — it
  widens the window before a genuine hang is attributed, which is the defect task 5141 introduced the
  per-test ceiling to fix.

  **Why a 2160s ceiling is safe on the BLOCKING gate.** Not because "no gate path runs heavy members" —
  that is false as stated. `REIFY_GATE_EXCLUDE_HEAVY=1` is set for every orchestrator-spawned role
  (`dark-factory-orchestrator.yaml`) and by `scripts/land.sh`, but setting the env var decides nothing:
  verify scopes its EFFECT to the `task` and `merge` roles alone, through each role's `heavy` field in
  `ROLE_TABLE` (`scripts/reify_verify/policy.py`), and `scripts/verify.sh --print-role-policy` prints
  the resolved partition per role.
  Those two, plus the sanctioned manual-land path, genuinely do not run heavy members — and that, not
  the env var, is what makes the tier safe where a red blocks a merge. Since task 7552 the tier is also
  safe in the stronger sense that it is reachable everywhere it applies.

  **Accepted residual: NONE (task 7552 retired it) — and here is the honest version of why.**
  `background`'s binding 3600s debug wall exceeds the 2160s ceiling by 1440s, comfortably more than
  the 1078.7s the pass was measured to take to reach the latest-starting heavy atom. That is the claim,
  stated against the clock that actually applies; the earlier form of this paragraph ("the wall
  strictly exceeds the ceiling") was true of the numbers and false of the mechanism. The two
  non-orchestrator paths close with it: a `scripts/verify.sh` run with `REIFY_GATE_EXCLUDE_HEAVY`
  unset runs under that same 3600s debug wall, and a bare `cargo nextest run` has no outer wall for
  the ceiling to be unreachable under at all — the last of those closes unconditionally and does not
  depend on any measurement.

  **What would re-open it.** A `background` debug pass whose build plus queue position exceeds 1440s —
  a cold `target/`, a heavier workspace, more heavy atoms left outside the LPT priority set. `O_bound`
  is a two-sample max, not a guarantee, so this residual is retired on measured evidence rather than
  proved absent. The cheap structural improvement, if it does re-open, is to give the three
  un-prioritised heavy atoms an LPT `priority` so they start with the other four: that removes the
  534s queue term outright and leaves `O` as a build-time fact alone. The expensive ones are the two
  named under "why the re-size" below, both still rejected.

  `.config/nextest.toml` keeps the CONTRACT that introduced the list — a role may be unreachable only
  if named both in that paragraph and in Assertion L's allowlist — with no members. Assertion L's
  residual branch is exercised by a synthetic-role fixture scaffold rather than by a live gap, so the
  machinery stays honest at zero members and a future residual needs no fixture work.

  **Why the re-size, and not either remedy DA6 originally offered.** Both were coverage/budget
  decisions needing the same kind of explicit human ruling DA5 got, and task 7552 took neither:

  - (a) Extending the exclusion to `task|merge|background` reduces main-tip heavy coverage and
    contradicts the stated "Role=background NEVER skips (the sweep IS the backstop)" contract.
  - (b) Role-scoping `background`'s walls past the ceiling is not merely undesirable, it is
    **structurally defeated**, and this is the load-bearing finding. dark-factory's `run_main_tip_sweep`
    calls `run_full_verification(..., role='background')` — the NON-merge branch of
    `_resolve_verify_timeout` — so the entire `--profile both --scope all` sweep is bounded by
    `verify_command_timeout_secs: 7200` in `dark-factory-orchestrator.yaml`. Raising verify.sh's INNER
    walls above ~3600s for `background` buys nothing unless that OUTER wall is also raised past the
    ceiling — which is exactly the "one hung heavy test stalls the cadence sweep for 13 hours" outcome
    (b) was rejected for, now with a second repo's config in the blast radius.
    (Correction, task 13155: on the non-merge branch a cold checkout takes
    `verify_cold_command_timeout_secs` instead, which was dark-factory's 5400 default until task 13155
    set it to 7200. The bound is now 7200 either way.)

  The third path is the one DA6 named itself and ordered first, and it is strictly better than either:
  re-sizing under the existing wall dissolves the gap instead of answering it, and deletes the residual
  machinery's live user rather than moving it.

  **The offline 13h release wall STAYS, on a different basis.** Its ORIGINAL justification is gone:
  at a 2160s ceiling the 90m (5400s) BASE release wall clears it by 3240s — comfortably more than the
  580s that release, heavy-only build was measured to take — so "13h exists to make the per-test
  ceiling the binding bound" is no longer true of anything. (That comparison is made against the
  corrected rule, not the superseded one: 3240s of headroom against a 580s build, not merely
  5400 > 2160.) A second basis survives and was
  never the stated one — WHOLE-RUN headroom for the lane's `--run-ignored all` release pass, whose
  recorded sub-runs reach 2625s against that 5400s base wall (barely 2x) while heavy membership has
  grown from 6 atoms to 8 since the lane was designed. (Task 7552's own timed runs of that pass, 770s
  and 671s, ran against a PRE-BUILT target and bound the execution half only; they are a floor under the
  2625s figure, not a replacement for it.) This is recorded explicitly so a future reader neither
  deletes the scoping against a rationale that is already gone, nor keeps it for one.
  `scripts/verify.sh` carries the same restatement at all three sites that used to assert the old one.

  **Mechanised, not asserted — but mechanising the WRONG rule is what let 3240s land.** That is the
  lesson this paragraph has to carry, not just the assertion list.
  `tests/infra/test_nextest_slow_priority.sh` derives the heavy set from
  `scripts/heavy-test-filter-lib.sh` and the role sets, walls and per-role profiles from
  `scripts/verify.sh`: Assertion J requires a 2160s block per heavy atom, K requires every slow-timeout
  override to classify as heavy or gate-resident, K-tier (new in 7552) requires the heavy tier to stay
  strictly ABOVE the gate-resident tier — newly load-bearing now the two are within 1.2x rather than 24x —
  and L requires every heavy-RUNNING role to either reach the ceiling or be an enumerated residual.

  L's reachability predicate now lives in ONE helper, `_role_class`, as
  `wall - ceiling > L_START_OFFSET_BUDGET_SECONDS`, with the RESIDUAL branch written as its exact
  complement so no role can fall between them. That budget (1079s) is the ONLY measured literal in the
  file and cannot be otherwise — the seconds a pass takes to reach a test are a property of the build
  and of nextest's scheduling, and no file in the tree states them — so it is kept honest by being
  compared only against a DIFFERENCE of two file-derived numbers. Two fixtures were added with it,
  because the predicate changed shape: one seeds a wall that EXCEEDS the ceiling but not by the budget
  (the false green itself, which the old rule accepted), and one seeds a roomy ceiling that must still
  classify REACHABLE, without which a budget that failed to parse would reject every role and look
  like rigour.
  DA6 predicted "L reds again, deliberately, once remedy (a) lands and the `background` entry goes
  stale". **That prediction came true through a different remedy and is now closed**: L red-lit on the
  re-size, not on remedy (a), and the allowlist entry and the config's residual note were retired in the
  same commit — which is what the guard was built self-cleaning to force. L's residual allowlist is now
  EMPTY, so its residual branch has no live user; it is kept honest by a synthetic-role fixture scaffold
  rather than by a real gap. `tests/infra/test_occt_flock_gate.sh` T14-T17 pin offline's role-scoped
  wall and T18-BG (new in 7552) pins `background`'s base 60m/90m walls and its heavy membership, the two
  facts the re-size rests on.

  **Addendum, 2026-12-06 (task 9103, S18 η1): the reachability checks moved off `verify.sh`'s source.**
  Assertion L and K's gate-resident reachability conjunct, with its K-neg (xv) fixture, now live in
  `tests/infra/test_verify_role_policy.py`. That member reads each role's default profile, walls and
  heavy partition from `python3 -I -B scripts/verify.py --print-role-policy`, and the ceilings from
  `.config/nextest.toml` via tomllib. It applies the unchanged predicate `binding_wall − ceiling > 1079s`
  to both tiers, and the budget literal now lives there. K keeps the classification, the priority and
  the test() resolution conjuncts. The residual allowlist, its config entry-line grammar and the
  synthetic-role scaffold were deleted with no live member to port, so an unreachable role is now
  simply red. The `_role_class`, `L_START_OFFSET_BUDGET_SECONDS` and `L_RESIDUAL_ROLES` mentions above
  are history.

  **Addendum, 2026-12-08 (task 10837): the offline lane owns the debug run of the heavy set, and the
  `background` sweep is off.** This DA names the `background` main-tip sweep as the role that runs the
  heavy set in debug. That sweep is off for every project (`main_tip_sweep_enabled: false` in
  `dark-factory-orchestrator.yaml`; Leo 2026-11-29, esc-10458-1 ruling 4), which left the debug run of
  the heavy set with no runner. (Correction, task 13093: dark-factory's review checkpoint Phase 1 has
  run role=`background`, heavy set included, since dark-factory task 5628, so the debug heavy run was
  not left without a runner; the offline lane became its dedicated runner.) Since task 10837 the offline lane is that runner: `offline` runs the
  heavy filter in debug and then in release, each under the role's 13h wall, and a debug red does not
  stop the release pass, because a role that does not fail fast defers a red test pass to the end of
  the run (since task 12235 a red node-lane step, the gui vitest step included, is deferred too, so it
  stops neither heavy pass). The `background` paragraphs above record the bound the 2160s ceiling was sized
  under. dark-factory task 12492 has since removed the sweep itself; the `background` role and its
  walls remain in verify's role table, and dark-factory's review checkpoint (its Phase 1) still runs
  that role, heavy set included. The ceiling is unchanged; the
  offline debug pass's measured start offset is in the task-10837 section of
  `docs/notes/heavy-test-per-test-duration-measurement.md`. That run also timed the pole test at
  644.4s in debug, above the 545.2s M above: 2160s is 3.35x it, so the 3x floor still holds, with less
  margin.

  **Follow-up tickets, both discharged by task 7552.** `tkt_0RTN426YPJ2JWVP3YGQQZ8KH7C` (measure the
  heavy set, including the `#[ignore]`d convergence studies) — done twice over: the release pass it
  asked for, and then the debug pass and pre-test-start overhead the first re-size turned out to need.
  Evidence for both in `docs/notes/heavy-test-per-test-duration-measurement.md`.
  `tkt_0RTN0PQ35EZGXGQ7WF2HXZE2N9` (the `background` reachability gap) — dissolved rather than
  answered, per the sequencing DA6 itself prescribed, and dissolved on the CORRECTED bound rather than
  the 0.9x one it was first closed against. Re-open it if a re-measured `O` exceeds 1440s; "what would
  re-open it" above says what to try first.

  **Rejected: role-scoping the ceiling in the DERIVED config (option D, esc-6485-3).** It would dissolve
  the verify.sh-mediated paths but not a bare `cargo nextest run`, and `gen-nextest-config.sh` is a
  line-anchored sed rewriter whose ceiling literal is not unique across blocks — doing it correctly needs
  a section-aware pass keyed on each block's `filter =` line plus new test pins. A task of its own.

## 5. Pre-conditions / substrate (G3 — all verified present this session)

- **`.config/nextest.toml` exists** with the `occt` test-group + the #4627 LPT priority overrides;
  nextest 0.9.x supports binary/test filter expressions and `--run-ignored all`. ✔
- **`scripts/verify.sh` role dispatch** (`DF_VERIFY_ROLE` `case`, ~line 414; error at ~432) knows only
  `task|merge` today — the `offline` arm is a clean addition. ✔
- **The heavy tests all exist and are shaped as the design describes** — `determinism.rs`
  (`default_parallel_tolerance_equivalent_across_thread_counts` + thread-sweep bit-stability tests),
  `analytical_validation.rs` (P2 tests + `#[ignore = "convergence study; run explicitly with --ignored"]`
  on `cantilever_faithful_convergence_study` @832 / `cylinder_lame_convergence_study` @1367),
  `modal_benchmarks.rs` (`cfg_attr(debug_assertions, ignore)` release-gate), `buckling_smoke.rs`
  (`#[cfg_attr(debug_assertions, ignore = "heavy buckling solve; release-only")]` @75/148/305/425),
  the `reify-eval` OCCT FEA binaries (`tensegrity_t0a.rs`, `fea_diagnostics_e2e.rs`, …). ✔
- **Drift-guard precedent exists** — `tests/infra/test_nextest_slow_priority.sh` already resolves each
  nextest filter atom to `crates/<pkg>/tests/<bin>.rs`; the partition guard extends this pattern. ✔
- **No novel `.ri` grammar** — this PRD is shell/config/test infra; the G3 grammar gate is trivially
  satisfied (no new syntax). ✔
- **No warm-worktree dependency for Part A.** The filter/role/smoke/runner/guard run anywhere; only
  Part B needs the (already-live) warm-lane CoW pool. So Part A is genuinely independently shippable
  with no infra prerequisites. ✔

## 6. Cross-PRD relationship + seam ownership (G4)

Two PRDs, split across repos — the same cross-repo seam class as cpu-governance (α/β/γ ↔ ζ) and the
warm-lane D8 seam in `CLAUDE.md`: **reify ships the primitives, dark-factory wires the consumer.**

| Deliverable | Owner | Depends on |
|---|---|---|
| `heavy` filter, `offline` role, thin smoke, `run-offline-deep.sh`, `REIFY_GATE_EXCLUDE_HEAVY` seam, partition drift-guard | **reify (Part A — this PRD)** | existing nextest + verify.sh only |
| `on_post_merge` trigger (`harness.py`/`merge_queue.py`) | **dark-factory (Part B)** | Part A |
| singleton lane worker: single-flight / coalesce / always-from-head (`workflow.py`) | **dark-factory (Part B)** | Part A; warmer-builds Phase-1 (warm-lane pool — **live**, task ε #4663) |
| dedup'd fix-task spawn (failing-test-set signature) + `escalate_info`/`escalate_blocker` staging | **dark-factory (Part B)** | Part A |
| second persistent-worktree instantiation (`_offline-deep`, Phase-1 machinery, `git_ops.py`) | **dark-factory (Part B)** | warm-lane pool (live) |
| **`flip-gate-exclude-heavy`** — set `REIFY_GATE_EXCLUDE_HEAVY=1` in `dark-factory-orchestrator.yaml` verify env | **dark-factory (Part B)** | **cross-project edge → Part A knob leaf** + Part B lane-live leaf |

**The flip seam contract (the one interface both PRDs must agree on):**
> `scripts/verify.sh`, on role `task`/`merge`, applies the nextest filter `not (heavy)` **iff**
> `REIFY_GATE_EXCLUDE_HEAVY` is exactly `1`; for any other value (unset/empty/0) the gate runs the
> full set unchanged. The variable is read from the environment so `dark-factory-orchestrator.yaml`'s verify env
> can set it without a reify code change. Flipping it is immediate and reversible.

**Ownership is unambiguous — no reciprocal "the other owns it" pattern.** Part A owns the seam + the
default (`0`); Part B owns the pull (`1`) *and* the async lane that makes the pull safe. The
cross-project dependency edge is wired at decompose time (Part B's flip task deps-on Part A's knob
leaf), per the user directive to "make the flip immediate."

## 7. Out of scope (Part A)

- The entire dark-factory async lane (trigger, worker, single-flight, dedup, fix-spawn, escalation) — Part B.
- The gate flip itself (`REIFY_GATE_EXCLUDE_HEAVY=1`) — Part B pulls the seam.
- A dedicated lean build profile for the lane (design §8/§10 "optional") — deferred follow-up.
- Re-measuring the exact warm-gate seconds saved — tactical (§10); does not gate this PRD.
- Fixing any test that turns out RED when a currently-`#[ignore]`'d convergence study is first run
  first-class offline — surfaced as a finding (a normal fix task), **not** a Part-A blocker; the lane
  is non-blocking by design (D1).

## 8. Invariants / do-nots

- **Additive only on landing.** `REIFY_GATE_EXCLUDE_HEAVY` defaults to `0`; Part A must not change
  what the gate runs (beyond adding the cheap smoke). No heavy test may run *nowhere* at any point.
- **Partition completeness.** The heavy set (offline) ⊕ the gate-smoke set must have **no overlap and
  no orphan** — every heavy test runs offline; the smoke is a distinct lighter binary. The drift-guard
  enforces this executably (not a tabulated promise).
- **Off the merge jobserver.** The `offline` role must never draw from `/tmp/reify-jobserver-*`
  (priority-blind admission) — `CARGO_MAKEFLAGS` unset.
- **Idle class.** The `offline` role runs at `nice -n 19 ionice -c3`; it must yield completely to any
  normal-class thread.
- **Keep the gate smoke.** Do not pull *all* solver coverage off the gate — gross regressions must
  still fail synchronously with commit-level attribution (holds trivially in Part A since the flip is
  Part B's; the smoke is authored here).
- **Resolve-to-disk filters.** Every `heavy` filter atom must resolve to a real
  `crates/<pkg>/tests/<bin>.rs` (drift-guard assertion) — a typo'd filter silently matching nothing is
  a coverage hole.

## 9. Decomposition plan (leaf tasks — each names a user-observable signal, G2)

> All leaves are reify-local, verifiable without any orchestrator wiring. `metadata.files` follows the
> tight-or-empty rule (name a file only on a high-confidence anchor; `[]` otherwise).

- **A1 — `heavy` nextest filter (single source of truth) + resolve-to-disk drift atoms.** Define the
  binary-level `heavy` expression consumed by both views. *Signal:* the expression is committed and
  each atom resolves to a real `crates/<pkg>/tests/<bin>.rs`; asserted by A6. *Files:* `.config/nextest.toml`
  (and/or a `verify.sh` filter constant — decided at impl). `grammar_confirmed: true` (no `.ri`).
- **A2 — `DF_VERIFY_ROLE=offline` role in `scripts/verify.sh`.** Add the role `case` arm (idle class,
  release profile, `heavy` + `--run-ignored all`, jobserver-detached); update the `want task|merge`
  error to `want task|merge|offline`. *Signal:* `DF_VERIFY_ROLE=offline ./scripts/verify.sh test
  --print-plan` emits a plan running exactly the `heavy` filter + `--run-ignored all` at
  `nice -n 19 ionice -c3`, release only. *Files:* `scripts/verify.sh`.
- **A3 — thin gate smoke binary.** New `crates/reify-solver-elastic/tests/solver_gate_smoke.rs`:
  determinism 1-vs-2 threads (exact bit-stability — no numeric floor), one analytical benchmark at a
  **coarse tolerance pinned to an already-passing bound** (e.g. the existing `_within_5pct_` cantilever
  P1 tolerance — G6: above the P1-tet bending-lock floor). *Signal:* the smoke binary compiles and its
  tests pass on the gate under `not (heavy)`; visible in `--print-plan` / `nextest list`. *Files:*
  `crates/reify-solver-elastic/tests/solver_gate_smoke.rs`.
- **A4 — `REIFY_GATE_EXCLUDE_HEAVY` knob-gated gate exclusion (default 0).** Gate roles apply
  `not (heavy)` iff the knob is exactly `1`. *Signal:* knob unset/0 → gate `--print-plan` unchanged
  (heavy still runs); knob=1 → gate `--print-plan` runs `not (heavy)`. **This is the cross-project
  flip seam** Part B's flip task depends on. *Files:* `scripts/verify.sh`.
- **A5 — `scripts/run-offline-deep.sh` one-shot runner.** Thin wrapper: `DF_VERIFY_ROLE=offline
  ./scripts/verify.sh test …` (release, heavy + ignored). The reify-local executable consumer of the
  `offline` role (G1) and the manual bridge during the Part-B window. *Signal:* running it executes
  the heavy set + ignored studies off-gate at idle priority and reports pass/fail. *Files:*
  `scripts/run-offline-deep.sh`.
- **A6 — `tests/infra/test_verify_offline_partition.sh` drift-guard + registry row.** Asserts: (a)
  offline plan = `heavy` + `--run-ignored all`; (b) knob=1 gate plan = `not (heavy)`, no heavy leak;
  (c) knob=0 (default) gate plan unchanged; (d) heavy ⊕ smoke partition, no overlap/orphan; (e) each
  `heavy` atom resolves to disk. Register in `scripts/verify-pipeline-infra-tests.txt`. *Signal:* the
  infra test runs green in the verify pipeline and fails on a deliberately broken partition. *Files:*
  `tests/infra/test_verify_offline_partition.sh`, `scripts/verify-pipeline-infra-tests.txt`.

**Suggested edges:** A2→A1; A4→A1; A5→A2; A6→{A1,A2,A3,A4}. A3 independent. (Finalized at decompose.)
**Cross-project edge (wired at decompose, per user directive):** Part B `flip-gate-exclude-heavy`
→ **A4** (and → Part B lane-live leaf).

## 10. Open (tactical) questions

- **Exact `heavy` membership.** Finalize the binary list against fresh measured timings (which
  `reify-eval` OCCT binaries are the ≈113 s + ≈95 s poles — `tensegrity_t0a` + `fea_diagnostics_e2e`
  are the leading candidates from the LPT set). A6 makes whatever is chosen auditable.
- **`--test-threads=N` default for the `offline` role.** Design §6: start modest (not 1), measure,
  tune; N balloons the thread-sweep tests if too low, over-subscribes if too high. Pick a starting N;
  it is a knob, not frozen.
- ~~**Do the currently-`#[ignore]`'d convergence studies pass when first run first-class offline?**~~
  **SETTLED, task 7552 (2026-09-22): YES, both pass.** Executed first-class for the first time on any
  path, under the offline lane's own `--run-ignored all` invocation, twice:
  `cantilever_faithful_convergence_study` 44.5s / 32.1s and `cylinder_lame_convergence_study` 2.8s /
  2.5s, PASS in both runs. Cost is modest, not the unknown DA6 feared — they rank 17th and 32nd of 52
  by duration. No RED, so the non-blocking D1 fix-task path was not needed. Evidence:
  `docs/notes/heavy-test-per-test-duration-measurement.md`.
- **Precise warm-gate seconds saved post-LPT.** A Phase-0-style warm `DF_VERIFY_ROLE=merge` timing
  once the partition exists quantifies the win; not required to ship Part A (premise confirmed
  structurally in §1).
- **Does DA5's `scripts/land.sh` heavy carve-out still earn its keep, now that its diagnosability
  premise is gone?** Raised by task 7552 (2026-09-22) and deliberately NOT re-decided by it: DA5 is a
  ratified human ruling and only its owner may move it. DA5's recorded trade was local-land
  DIAGNOSABILITY over pre-merge-blocking local-land COVERAGE, and the diagnosability half is now
  false — DA6's ceiling is 2160s against this path's own 3600s debug wall, so a heavy hang on a
  carve-out-free local land is terminated by name rather than degrading to the `timeout` exit-124
  zero-attribution shape the trade was built to avoid. The full correction is inline in DA5; this
  entry exists so the question is findable from the index of what is still open, not only from the
  body of the decision it changed. What survives is a pure coverage-vs-latency call: keep the
  carve-out and let the offline lane's ~2-minute SHA-based poll backstop pick the commit up, or drop
  it and pay the full heavy set on every local land to get the coverage pre-merge-blocking. Either
  branch is a default flip, not new mechanism — the knob is already
  `${REIFY_GATE_EXCLUDE_HEAVY:-1}`. Nothing is blocked while this sits open.
