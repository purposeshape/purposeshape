# Provenance — vendored `warm_lane_golden` records

This directory holds a byte-for-byte copy of dark-factory's canonical golden
warm-lane records, the records reify's `scripts/warm-lane-audit.sh` reads
(PRD `docs/prds/v0_6/warm-lane-scripts-one-lock-one-env-one-oracle.md`,
stream S20 leaf L5, Companion D5; ruled Q4 a). This file is reify's own
record of the copy. It is not one of the copied bytes.

## The rule

> **The four JSON files belong to dark-factory's producers. Never hand-edit
> them here, never open them in an editor that rewrites on save, and never run
> a formatter over them.** A change reaches this directory only by the refresh
> procedure below.

## Copy source

- Repository: dark-factory (`/home/leo/src/dark-factory`), directory
  `orchestrator/tests/fixtures/warm_lane_golden/`.
- Copied from dark-factory `main` at
  `9495a97a983f4485c0f75665ae9e41621b88cd83`.
- Last dark-factory commit that changed the goldens at that `main`:
  `d011c503ea01776b6567873e1b2e86ddb8f92b9a` "feat(plan_tools): steps carry
  reproduces and an added_at stamp" (dark-factory task 7052, plan step-8),
  which landed by `b020752c5fd95473300ed78c90ead7387b1934f4` "Merge task/7052
  into main".

| File | dark-factory blob id | Consumer |
|---|---|---|
| `plan.json` | `237bd3960a71c1794b9457288c43a261554de42b` | `tests/infra/test_warm_lane_audit.sh`, `tests/infra/test_warm_lane_golden_fixtures.sh` |
| `lane-state.json` | `3ce3ecd8d215995639bae8559b2a1b68ceb3c0b6` | `tests/infra/test_warm_lane_audit.sh`, `tests/infra/test_warm_lane_golden_fixtures.sh` |
| `lane-state-released.json` | `d76de3429468b470b1af13df0c8fd1929dbd4e21` | `tests/infra/test_warm_lane_audit.sh`, `tests/infra/test_warm_lane_golden_fixtures.sh` |
| `lane-states.json` | `d181b806fe09ec322c9c6ea82825b5ed75a147c6` | `tests/infra/test_warm_lane_audit.sh`, `tests/infra/test_warm_lane_golden_fixtures.sh` |

`git hash-object <file>` on each vendored file must print the blob id in its
row.

The code site that produces each record, and the pinning test that regenerates
it, are listed in dark-factory's own
`orchestrator/tests/fixtures/warm_lane_golden/PROVENANCE.md`. That table is
not repeated here.

## Refresh procedure

1. Confirm that dark-factory `main`'s
   `orchestrator/tests/test_warm_lane_golden_records.py` is green.
2. Set `DF_MAIN="$(git -C /home/leo/src/dark-factory rev-parse main)"` and copy
   each JSON file byte-for-byte:

   ```sh
   git -C /home/leo/src/dark-factory show \
     "$DF_MAIN:orchestrator/tests/fixtures/warm_lane_golden/<file>" \
     > tests/infra/fixtures/warm_lane_golden/<file>
   ```

3. Check that `git hash-object tests/infra/fixtures/warm_lane_golden/<file>`
   equals
   `git -C /home/leo/src/dark-factory rev-parse "$DF_MAIN:orchestrator/tests/fixtures/warm_lane_golden/<file>"`.
4. Bump the commit lines and the blob table above. The last-changing commit is
   `git -C /home/leo/src/dark-factory log -1 --format=%H "$DF_MAIN" -- orchestrator/tests/fixtures/warm_lane_golden/`.
5. Run `bash tests/infra/test_warm_lane_audit.sh`. If a case over the
   unmodified goldens (Block AA, or Block X's X17) turns red, the producer
   changed a field the audit reads. Fix the audit. Never edit a golden to make
   the suite pass. Run `bash tests/infra/test_warm_lane_golden_fixtures.sh`
   too: if its positive controls turn red, the producer renamed or dropped a
   field `tests/infra/warm_lane_golden_fixtures.py` substitutes. Fix the
   builder and its callers, not the golden.

## Refresh owner

Whoever changes one of dark-factory's serialisers for these records. The
dark-factory pinning test's module docstring names this directory and this
file as the second half of its refresh procedure.
