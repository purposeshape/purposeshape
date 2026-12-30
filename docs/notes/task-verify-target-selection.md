# Task verifies keep `-p`: compile cost against `--workspace` (task 12927)

Task 12927 (skip-unchanged-tests α2) measured building a task verify's test
programs by target under `--workspace` instead of with its `-p` list.

## Answer

Task verifies keep `-p`, and nothing in `scripts/` changed (ruling
esc-12927-1). On the small selections (2 to 3 crates), `--workspace` took 1.5 to
5.2 times the wall time and 2.1 to 5.8 times the CPU, and the rule was to switch
only if task verifies do not get slower
([PRD](../prds/v0_6/skip-unchanged-tests.md), "Task verifies").

**Those figures are from the state that gives `--workspace` the most extra
library tests to build:** every workspace crate had to be rebuilt. What a switch
costs when only some crates changed was not measured.

## What was compared

- **Arms.** A is today's `-p` list, B is `--workspace`. Both pass the same
  `--lib`, `--bin` and `--test` words from `programs.target_args`.
- **Host.** verify-trial: 32 threads, 125 GiB, rustc 1.96.0,
  cargo-nextest 0.9.152.
- **Base.** main `1b5c73db9ed` ("Merge task/13132 into main"), built once as a
  merge verify's debug pass and restored before each order of each branch.
- **States.** `base` is the restored target with the branch checked out;
  `after-X` is after arm X had built on it. Each branch ran in both orders.
- **Counting.** sccache was emptied before each build. Units are cargo units
  whose fingerprint the build touched. Disk is the growth of `target/debug`.
- **Debug pass only.** It is a task verify's default profile
  (`policy.ROLE_TABLE`). The gui pass and the mesh-worker prebuild are the same
  command in both arms.

### The state that was measured

To check out a branch over the restored target, the driver stamped every source
file to 2020 and ran `git checkout --force`. A forced checkout rewrites each
file whose timestamp no longer matches git's index, changed or not. So every
tracked file was newer than the target: external dependencies stayed built, and
cargo rebuilt every workspace crate it needed.

Seen three ways. In the measurement lane, none of the 8,954 tracked files still
carried the stamp. In a scratch repository (git 2.43.0, as on verify-trial), a
forced checkout rewrote a restamped unchanged file and a plain one left it. And
the B builds of 13171 and 8849 each compiled 49 packages, where the files
changed since the base reach 40 and 31.

## Results

One row per build. "Contended" is the share of the build during which a
production verify also ran.

| Task | Crates | Programs covered | Arm | State | Wall s | CPU s | Units | Test programs built | Of them library | Disk MB | Contended |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 13171 | 2 | 12 | A | base | 66.6 | 232 | 52 | 12 | 1 | 1738 | 0.86 |
| 13171 | 2 | 12 | B | base | 112.5 | 864 | 115 | 60 | 48 | -220 | 1.00 |
| 13171 | 2 | 12 | B | after-A | 61.2 | 709 | 90 | 60 | 48 | 9 | 1.00 |
| 13171 | 2 | 12 | A | after-B | 23.4 | 103 | 25 | 12 | 1 | 1739 | 0.00 |
| 13200 | 2 | 8 | A | base | 23.3 | 136 | 30 | 8 | 2 | 1497 | 0.00 |
| 13200 | 2 | 8 | B | base | 62.7 | 626 | 106 | 54 | 48 | 29 | 0.10 |
| 13200 | 2 | 8 | B | after-A | 61.3 | 553 | 90 | 54 | 48 | 34 | 0.00 |
| 13200 | 2 | 8 | A | after-B | 30.2 | 117 | 14 | 8 | 2 | 1499 | 1.00 |
| 13149 | 3 | 24 | A | base | 24.7 | 170 | 46 | 24 | 3 | 2521 | 1.00 |
| 13149 | 3 | 24 | B | base | 127.3 | 982 | 121 | 69 | 48 | 32 | 1.00 |
| 13149 | 3 | 24 | B | after-A | 105.1 | 844 | 105 | 69 | 48 | 38 | 1.00 |
| 13149 | 3 | 24 | A | after-B | 27.2 | 125 | 30 | 24 | 3 | 2522 | 1.00 |
| 12087 | 3 | 24 | A | base | 57.4 | 371 | 46 | 24 | 3 | 2480 | 1.00 |
| 12087 | 3 | 24 | B | base | 86.7 | 792 | 121 | 69 | 48 | -7 | 0.00 |
| 12087 | 3 | 24 | B | after-A | 84.0 | 646 | 105 | 69 | 48 | -4 | 1.00 |
| 12087 | 3 | 24 | A | after-B | 23.7 | 117 | 30 | 24 | 3 | 2482 | 0.00 |
| 13162 | 28 | 708 | A | base | 155.1 | 2436 | 772 | 708 | 27 | 5475 | 0.02 |
| 13162 | 28 | 708 | B | base | 123.8 | 2448 | 797 | 731 | 48 | -635 | 1.00 |
| 13162 | 28 | 708 | B | after-A | 24.0 | 278 | 66 | 62 | 23 | 8 | 1.00 |
| 13162 | 28 | 708 | A | after-B | 18.4 | 197 | 41 | 39 | 2 | 5634 | 1.00 |
| 8849 | 30 | 712 | A | base | 135.7 | 2425 | 779 | 712 | 29 | 4968 | 1.00 |
| 8849 | 30 | 712 | B | base | 136.4 | 2556 | 800 | 733 | 48 | -668 | 0.67 |
| 8849 | 30 | 712 | B | after-A | 32.6 | 290 | 62 | 60 | 21 | -8 | 1.00 |
| 8849 | 30 | 712 | A | after-B | 17.3 | 197 | 41 | 39 | 2 | 5627 | 0.00 |

From the `base` state, B against A:

| Task | Crates | Wall B/A | CPU B/A | Units B/A | Wall B − A s | CPU B − A s |
|---|---|---|---|---|---|---|
| 13171 | 2 | 1.69 | 3.73 | 2.21 | +45.9 | +632 |
| 13200 | 2 | 2.69 | 4.60 | 3.53 | +39.4 | +490 |
| 13149 | 3 | 5.15 | 5.79 | 2.63 | +102.6 | +812 |
| 12087 | 3 | 1.51 | 2.14 | 2.63 | +29.3 | +421 |
| 13162 | 28 | 0.80 | 1.01 | 1.03 | -31.3 | +12 |
| 8849 | 30 | 1.01 | 1.05 | 1.03 | +0.7 | +130 |

## What it shows

- **Small selections: B is slower** from the base, and also in the `after`
  states (wall 2.0 to 3.9 times, CPU 4.7 to 6.9 times). It builds all 48 library
  test programs against A's 1 to 3, because `--lib` cannot be limited to some
  packages under `--workspace`. These are counts; CPU was not split by unit.
- The pair with the least contention (13200) gave 2.7 times the wall time and
  4.6 times the CPU.
- **Large selections** (13162, 28 crates; 8849, 30 crates): B used 1.01 and 1.05
  times A's CPU. 13162's wall times differ in contention (0.02 against 1.00), so
  they are no finding; 8849's are level.
- **Disk goes the other way.** A adds 1.5 to 2.5 GB on the small selections and
  5.0 to 5.6 GB on the large ones. B adds next to nothing, because its programs
  replace the base's at the same paths. Leo prefers CPU to disk, so disk does
  not outweigh the CPU.

## What stays unshared without a switch

With B built first, A built again every covered program of the four small
branches (12 of 12, 8 of 8, 24 of 24, 24 of 24), and 39 of 708 on 13162 and 39
of 712 on 8849. So a small task verify shares no test program with a merge
verify, and the large ones share 669 of 708 and 673 of 712. This does not depend
on the state above. Leaf θ (task 12936) should expect it.

## How far it carries

- **Noise.** The builds ran at low priority beside production verifies, one run
  per cell, so CPU and units are firmer than wall time.
- **Few crates changed: unknown.** B then has only the stale library tests to
  rebuild. In a lane last built at the branch's own main, those would lie inside
  the verify's own selection, and B might not be slower at all.
- **The base was also behind the branches,** by 1 to 16 merges of main.
  `affected_crates` (`scripts/affected-crates-lib.sh`) from the base to each
  branch tip gives 40 crates (13171), 31 (12087, 8849) and all (13200, 13149,
  13162). The branches' own changes reach 2 (13171, 13200), 3 (13149, 12087),
  28 (13162) and 30 (8849). A restore that kept timestamps would probably still
  have rebuilt much that the small verifies do not cover.
- **Real lanes are often far behind.** verify-trial's verify ledger has 120 task
  verifies whose debug build ran as its own step, from 2026-12-25T09:25Z to
  12-30T02:11Z, all in one lane: 57 workspace, 39 of 27 to 39 crates, 24 of 2 to
  5. For those 24, `affected_crates` from the lane's previous verified head to
  the new one gives all crates in 11, 28 to 39 in 10, and 2 or 3 in 3. This is
  an upper bound on what cargo rebuilds: it answers "all" for some files cargo
  never compiles.
- **The workstation,** whose lanes are seeded from a warm base that follows
  main, was not measured.
- **The incremental case has no figures.** The driver's second experiment builds
  consecutive verified heads, one lane per arm. Only its first step has the
  forced-checkout effect. It had not started when these rows were copied; 8981
  had not finished and 5588 had not started.

## An option for Leo, not measured and not built

Switch only large selections. CPU was 1.01 and 1.05 times on the two finished
pairs, 5.0 to 5.6 GB of disk would be saved per build, and the programs that now
differ from the merge verify's would be shared.

The rows and the driver are not in the repository; these tables are the record.
