# Should the warm-base liveness prune cover `release/`?

**Task #9615 | 2026-12-25** | read-only measurement; nothing in `scripts/`, `tests/` or host config changed.

The prune in question is `refresh-warm-base.sh` Step 3b (header item 2b), which calls
`scripts/prune-unconsulted-target.sh --window-days 7 --prune-dead-unit-records --atime-probe <advancing dir>`
with one `--evidence-target` per sibling checkout (task #9520), on `<staging gen>/debug` only. Its per-entry
clone cost comes from `docs/notes/pruned-warm-base-seed-time-2026-12.md` (task #9616).

## 1. Answer

**No: the prune is not extended to `release/`.** Under the rule Step 3b applies to `debug/` (7-day window,
`--prune-dead-unit-records`, sibling-lane evidence from #9520), `_merge-verify`'s `release/` has **0 victims at
windows of 7, 10, 14, 21 and 30 days, with or without evidence**. The benefit is 0 s per seed and the cost is
0, so by the task's predefined test (proceed only if the benefit clearly exceeds the cost, in host time) there
is nothing to extend. The one window that selects anything, 3 days, would remove 2,819 of the base's 658,349
entries (0.43%), worth about 0.96 s per seed, in exchange for rebuild exposure on 399 workspace release units;
section 8 rejects it. The result holds today because `_merge-verify/target` was rebuilt cold on 2026-12-21;
section 9 says when it stops holding, and what to re-run.

## 2. Why the header says "debug only"

The scope was a sequencing choice. No correctness reason was recorded.

- `ce3871066c1` (#7426, 2026-09-11) wrote the scope line into the header: "Scope: base only (never a task
  lane, never _merge-verify); debug/deps only — release/ and debug/build are untouched."
- #7426's own task text scoped the prune to `debug/deps` and said not to combine changes.
- #8352 (`8898210d2cc`, 2026-10-08) and #9246 (`095e1b7bd05`, 2026-10-21) carried that scope over: Step 3b
  still hands the script `"${_new_gen_partial}/debug"` alone.
- The release extension was deferred to #7435 (still pending): measure `release/` separately, once the debug
  prune is E19-clean. #9615 is that measurement.

## 3. State measured

Live base: `base/target` -> `target.gen.673` (built 2026-12-25 01:28Z from
`/home/leo/src/warm-lanes/worktrees/_merge-verify`, basecommit `84868dd1a1`). Entries by profile and subdir
(`find | wc -l`):

| subdir | `debug/` | `release/` |
|---|---|---|
| `deps` | 193,210 | 3,935 |
| `.fingerprint` | 28,648 | 9,245 |
| `build` | 2,715 | 1,374 |
| `incremental` | 280,578 | 137,261 |
| other (by subtraction) | 22 | 19 |
| **profile total** | **505,173** | **151,834** |

`debug/` + `release/` = 657,007; the base holds 658,349 entries, so 1,342 sit outside both profile dirs.

`_merge-verify/target` was **rebuilt cold on 2026-12-21** (target born 08:37:35Z, `release/` born 10:00:07Z).
That rebuild was dark_factory gate κ (task 10789), run through the transient unit
`gate10789-base-incremental.service` (`rebuild-base.sh 82114923d2 incremental`). Host canon policy has been
`incremental` since 12-22.

`_merge-verify`'s `release/`, the tree the base is cloned from, holds:

| item | count |
|---|---|
| fingerprint units | 1,914 (9,360 entries) |
| units with deps | 1,710 (3,934 hashed deps files, 25,692,442,266 B apparent) |
| build-script units | 203 |
| `.dwo` shards | 0 |

The anchor (the newest `last_use` in this profile, from which the rule measures the window back) is
2026-12-25 13:52:54Z. The rule anchors per profile, so `release/` is judged against its own newest consult, not
`debug/`'s.

## 4. Method

Two methods, which agree exactly.

1. **A stat-only replay of the header rule** (a Python script in session scratch, not committed): per unit,
   `last_use` as `prune-unconsulted-target.sh`'s header defines it, against `anchor - window`, with and without
   the sibling evidence.
2. **The real `scripts/prune-unconsulted-target.sh`**, run on a `cp -a --reflink=always` copy of
   `release/{deps,.fingerprint,build}` (14,675 entries) placed in a scratch dir on the warm-lanes XFS, with
   `--prune-dead-unit-records --atime-probe <_merge-verify/target>` and one `--evidence-target` per
   `worktrees/*/target` (163 targets, 136 of them holding `release/.fingerprint`). `cp -a` preserves atime and
   mtime, so the copy carries the same liveness evidence as the original; the reflinked copy shares extents with
   the original, and the script deleted only from the copy, never from the real tree. The scratch dir was
   removed afterwards.

To re-run: reflink-copy the three dirs into a scratch dir, point `--atime-probe` at the original target, add the
sibling targets as evidence, and read the script's final `prune deps=... files= victim_bytes= records= dwo=`
line.

## 5. Victims

By window, `release/` of `_merge-verify` (units are compile units; "record entries" are the `.fingerprint` dir
and its files; "total entries" is deps files plus record entries):

| window | evidence | units | deps files | victim bytes | record entries | total entries |
|---|---|---|---|---|---|---|
| 30 d | none or 163 targets | 0 | 0 | 0 | 0 | 0 |
| 21 d | none or 163 targets | 0 | 0 | 0 | 0 | 0 |
| 14 d | none or 163 targets | 0 | 0 | 0 | 0 | 0 |
| 10 d | none or 163 targets | 0 | 0 | 0 | 0 | 0 |
| **7 d** | none or 163 targets | **0** | **0** | **0** | **0** | **0** |
| 3 d | none | 442 | 934 | 8,034,213,650 | 2,211 | 3,145 |
| 3 d | 163 targets | 399 | 823 | 7,930,658,067 | 1,996 | 2,819 |

The real script printed `files=0 victim_bytes=0 records=0 dwo=0` at 30, 14, 10 and 7 days. At 3 days with
evidence it printed `files=823 victim_bytes=7930658067 records=399 dwo=0`, and the copy went from 14,675 to
11,856 entries. The stat-only replay gave the same numbers in every row.

The 3-day victims are all workspace units: reify-eval 239, reify-solver-elastic 50, reify-eval-fea-tests 36,
reify-constraints 30, the rest fewer than 10 each. Sibling evidence saves 43 units (111 deps files, about 104 MB).

## 6. Variants

| variant | result |
|---|---|
| longer window, 10-30 d | 0 victims |
| record-only (a record with neither deps files nor a `build/` dir) | 1 unit, 3 entries |
| excluding build-script units | moot: 0 victims at 7 d, and no 3-day victim has a `build/` dir |
| shorter window, 3 d | rejected, see section 8 |

## 7. Benefit

Benefit = entries removed × per-entry clone cost after the record prune × seeds per day.

- **Per-entry cost**, from #9616 (`docs/notes/pruned-warm-base-seed-time-2026-12.md`, sections 1 and 3): 0.341 ms
  per entry pooled over gen.606's 1,265 seeds; 0.406 at three or more live verifies; 0.654 in the worst
  pre-prune cell. The seed stamps and the ledger carry no clone/post-clone split, and timing a fresh clone of a
  658k-entry tree would add I/O load to a shared host without changing the decision (at 7 d the benefit is 0
  for any per-entry cost).
- **Seeds per day**, from the orchestrator's syslog `acquire_warm_lane: acquired` lines: 142 over Dec 20-25,
  7-34 a day, about 24.

| window | entries | s/seed at 0.341 ms | s/day at ~24 seeds |
|---|---|---|---|
| 7 d | 0 | 0 | 0 |
| 3 d | 2,819 (0.43% of 658,349) | 0.96 | about 23 |
| 3 d, sensitivity (0.654 ms, 60 seeds/day) | 2,819 | 1.84 | 111 |

## 8. Cost

- **7 d: nothing is selected, so the prune causes no rebuild.**
- **Who builds `release/`** (`data/verify-logs/verify-runs.jsonl`, last 14 days, 695 runs): task verifies run
  `--profile debug` (291); `release/` is built by merge (246, on `_merge-verify`, which is never seeded),
  offline (145) and background (13). Lanes rarely build `release/`.
- **Of all seed-stamped checkouts, 17 wrote release units after their seed**: 233 distinct units, mostly
  workspace crates rebuilt from source changes, plus 8 registry variants that are absent from both the base and
  `_merge-verify`. Those writes are not prune exposure: the prune did not remove them, the lanes' own edits
  invalidated them.
- **3 d would put 399 workspace release units (7.9 GB) at rebuild risk** to save at most about 1 s per seed. It
  is also shorter than the 7-day window that #9520 found already too short for debug. Leo's 2026-10-08 ruling
  ("CPU is much more scarce than space") weighs rebuild CPU above clone I/O wait.

Benefit does not clearly exceed cost at any window; at 7 d it is 0.

## 9. Why this differs from the task's 10-29 figure, and when to re-open

The task text quoted 26,917 entries (-16% of the tree) and 70 GB of dead release units. That is gen.602's
figure, measured 2026-10-29 (dark_factory plan 3190 Round 5) after **72 days** of accrual since the 2026-08-18
cold build. Today's `release/` has accrued for **4 days** since gate κ's 2026-12-21 rebuild. Dead release entries
accrue only between cold rebuilds of `_merge-verify`.

Projection, an extrapolation and not a measurement: at gen.602's rate (about 414 entries a day past the window),
W7-dead release entries reach about 12.4k some 37 days after 12-21 (7 days of window plus 30 of accrual). That
is about 4.2 s per seed at 0.341 ms, and about 1.9% of today's tree.

**Re-open condition:** re-run section 4's method once `_merge-verify`'s `release/` has gone 30 or more days
without a cold rebuild. Proceed only if (W7-with-evidence entries × per-entry cost × seeds per day) clearly
exceeds the measured CPU of prune-caused release rebuilds. Pending task #7435 covers the same extension
(`release/deps`) and is the vehicle; its architect should start from this note.

## 10. Context, not examined

- Under host policy `incremental` (gate κ, since 12-22), `*/incremental` holds **417,839 of gen.673's 658,349
  entries (63%)**: `debug/` 280,578 and `release/` 137,261. The prune's unit grammar (`-<16 hex>`) never matches
  those dirs, whose names end in a 13-character base36 token.
- Whole-seed p50 of ledger-distinct seeds by day: 12-21 85 s, 12-22 19 s, 12-23 90 s, 12-24 232 s, 12-25 825 s.
- Hypothesis: incremental growth under policy `incremental`, not release units, drives today's seed cost. Not
  examined here; it needs its own measurement (a clone-time split by subdir, or a seed from a base with
  `incremental/` excluded).
