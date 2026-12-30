# Task verifies keep `-p`: compile cost against `--workspace` (task 12927)

Task 12927 (skip-unchanged-tests α2) measured building a task verify's test
programs by target under `--workspace` instead of with its `-p` list.

## Answer

Task verifies keep `-p`, and nothing in `scripts/` changed. The rule was to
switch only if task verifies do not get slower
([PRD](../prds/v0_6/skip-unchanged-tests.md), "Task verifies"; rulings
esc-12927-1 and esc-12927-2). Replaying consecutive task-verify heads,
`--workspace` was slower on all five small selections (2 to 5 crates): 1.2 to
2.2 times the wall time and 1.2 to 4.5 times the CPU. Summed over them it took
231 s against 142 s of wall time and 2,063 against 789 CPU s. On large
selections (28 to 35 crates) CPU was level.

How much slower depends on what changed since the lane's last build. The cost
is large where crates outside the verify's selection had changed, which is the
usual case on verify-trial (21 of 24 small task verifies).

## What was compared

- **Arms.** A is today's `-p` list, B is `--workspace`. Both pass the same
  `--lib`, `--bin` and `--test` words from `programs.target_args`.
- **Host.** verify-trial: 32 threads, 125 GiB, rustc 1.96.0,
  cargo-nextest 0.9.152. It was running production verifies for most of the
  builds.
- **Counting.** sccache was emptied before each build. Units are cargo units
  whose fingerprint the build touched. Disk is the growth of `target/debug`.
  "Contended" is the share of the build during which a production verify also
  ran. "Load at start" is the host's 1-minute load average as the build began.
- **Debug pass only.** It is a task verify's default profile
  (`policy.ROLE_TABLE`). The gui pass and the mesh-worker prebuild are the same
  command in both arms.
- **Experiment 2, incremental (the main evidence).** Task-verify heads from
  verify-trial's verify ledger, each built with the crates that verify had
  selected. Each arm had its own lane, which kept its target from head to head,
  and the arm that went first alternated. Both lanes started from experiment
  1's base target. Step 0 was a workspace verify, the same command in both
  arms, and rebuilt every workspace crate, so it is not shown. Steps 1 to 3 are
  the next three verified heads after it (12-29T23:52 to 12-30T00:23). Step 4
  jumps back to 12-29T19:28, and steps 5 to 7 are the three that followed that
  one.
- **Experiment 1, everything stale.** Seven branches, each built over one base
  target, with every workspace crate rebuilt (below).

## Experiment 2: consecutive heads

"Crates changed" is `affected_crates` (`scripts/affected-crates-lib.sh`) from
the previous step's head to this one.

| Step | Head | Crates selected | Crates changed | Programs covered | Arm | Wall s | CPU s | Units | Test programs built | Of them library | Disk MB | Contended | Load at start |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c63423797fe | 3 | all | 24 | A | 25.6 | 143 | 36 | 24 | 3 | 2534 | 1.00 | 16 |
| 1 | c63423797fe | 3 | all | 24 | B | 57.0 | 641 | 87 | 58 | 37 | 39 | 1.00 | 19 |
| 2 | 78c3fed5c0e | 2 | 2 | 8 | A | 14.6 | 58 | 10 | 8 | 2 | 0 | 1.00 | 24 |
| 2 | 78c3fed5c0e | 2 | 2 | 8 | B | 24.9 | 86 | 10 | 8 | 2 | 0 | 1.00 | 30 |
| 3 | 980c258a7a4 | 3 | 3 | 24 | A | 29.0 | 138 | 27 | 24 | 3 | 10 | 1.00 | 50 |
| 3 | 980c258a7a4 | 3 | 3 | 24 | B | 34.3 | 162 | 27 | 24 | 3 | 11 | 1.00 | 74 |
| 4 | 0fd5576bbb8 | 35 | all (jump) | 747 | A | 176.1 | 2406 | 791 | 747 | 33 | 5531 | 1.00 | 101 |
| 4 | 0fd5576bbb8 | 35 | all (jump) | 747 | B | 212.7 | 2589 | 804 | 760 | 39 | -161 | 1.00 | 88 |
| 5 | 329468e4c7f | 3 | 35 | 24 | A | 44.5 | 231 | 32 | 24 | 3 | -25 | 1.00 | 55 |
| 5 | 329468e4c7f | 3 | 35 | 24 | B | 74.4 | 694 | 77 | 54 | 33 | 33 | 1.00 | 159 |
| 6 | 896e63cb974 | 28 | all | 708 | A | 109.2 | 2416 | 732 | 708 | 27 | 8 | 0.06 | 14 |
| 6 | 896e63cb974 | 28 | all | 708 | B | 106.3 | 2391 | 726 | 711 | 29 | -23 | 0.00 | 27 |
| 7 | a37ea61f10c | 5 | 28 | 36 | A | 27.8 | 219 | 52 | 36 | 4 | 3596 | 0.00 | 13 |
| 7 | a37ea61f10c | 5 | 28 | 36 | B | 40.1 | 480 | 72 | 60 | 27 | -11 | 0.00 | 27 |

| Step | Crates selected | Crates changed | Wall B/A | CPU B/A | Units B/A | Wall B − A s | CPU B − A s |
|---|---|---|---|---|---|---|---|
| 1 | 3 | all | 2.23 | 4.49 | 2.42 | +31.4 | +499 |
| 2 | 2 | 2 | 1.71 | 1.49 | 1.00 | +10.3 | +28 |
| 3 | 3 | 3 | 1.18 | 1.17 | 1.00 | +5.3 | +24 |
| 4 | 35 | all (jump) | 1.21 | 1.08 | 1.02 | +36.6 | +183 |
| 5 | 3 | 35 | 1.67 | 3.01 | 2.41 | +29.9 | +464 |
| 6 | 28 | all | 0.97 | 0.99 | 0.99 | -2.9 | -25 |
| 7 | 5 | 28 | 1.44 | 2.19 | 1.38 | +12.3 | +260 |

- **Small selections: B was slower every time.**
- **Where other crates had changed** (steps 1, 5 and 7), B built 37, 33 and 27
  library test programs against A's 3, 3 and 4, because `--lib` cannot be
  limited to some packages under `--workspace`. It took 1.4 to 2.2 times the
  wall time and 2.2 to 4.5 times the CPU.
- **Where only the selection's own crates had changed** (steps 2 and 3), both
  arms built the same number of units. B still took 1.2 to 1.7 times the wall
  time and 1.2 to 1.5 times the CPU, but the load was higher when B's builds
  started (30 against 24, and 74 against 50), so this run cannot tell that
  difference from noise.
- **Large selections were level.** Step 6 (0.97 wall, 0.99 CPU) had almost no
  contention, the cleanest pair here. Step 4, the jump, gave 1.21 and 1.08.
- **Disk goes the other way.** A's lane grew by 2.5, 5.5 and 3.6 GB at steps
  1, 4 and 7 and by under 25 MB at the others: 11.7 GB over steps 1 to 7. B's
  lane shrank by 0.1 GB. Leo prefers CPU to disk, so disk does not outweigh
  the CPU.

## Experiment 1: every crate stale

To check out a branch over the base target (main `1b5c73db9ed`, "Merge
task/13132 into main", built once as a merge verify's debug pass), the driver
stamped every source file to 2020 and ran `git checkout --force`. A forced
checkout rewrites each file whose timestamp no longer matches git's index,
changed or not. So every tracked file was newer than the target: external
dependencies stayed built, and cargo rebuilt every workspace crate it needed.

This was checked three ways. In the measurement lane, none of the 8,954 tracked
files still carried the stamp. In a scratch repository (git 2.43.0, as on
verify-trial), a forced checkout rewrote a restamped unchanged file and a plain
one left it. And the B builds of 13171 and 8849 each compiled 49 packages,
where the files changed since the base reach 40 and 31.

It is the state that gives `--workspace` the most extra library tests to build.
Each branch ran in both orders. `base` is the restored target with the branch
checked out; `after-X` is after arm X had built on it.

| Task | Crates | Programs covered | Arm | State | Wall s | CPU s | Units | Test programs built | Of them library | Disk MB | Contended | Load at start |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 13171 | 2 | 12 | A | base | 66.6 | 232 | 52 | 12 | 1 | 1738 | 0.86 | 24 |
| 13171 | 2 | 12 | B | base | 112.5 | 864 | 115 | 60 | 48 | -220 | 1.00 | 57 |
| 13171 | 2 | 12 | B | after-A | 61.2 | 709 | 90 | 60 | 48 | 9 | 1.00 | 34 |
| 13171 | 2 | 12 | A | after-B | 23.4 | 103 | 25 | 12 | 1 | 1739 | 0.00 | 20 |
| 13200 | 2 | 8 | A | base | 23.3 | 136 | 30 | 8 | 2 | 1497 | 0.00 | 12 |
| 13200 | 2 | 8 | B | base | 62.7 | 626 | 106 | 54 | 48 | 29 | 0.10 | 9 |
| 13200 | 2 | 8 | B | after-A | 61.3 | 553 | 90 | 54 | 48 | 34 | 0.00 | 10 |
| 13200 | 2 | 8 | A | after-B | 30.2 | 117 | 14 | 8 | 2 | 1499 | 1.00 | 8 |
| 13149 | 3 | 24 | A | base | 24.7 | 170 | 46 | 24 | 3 | 2521 | 1.00 | 14 |
| 13149 | 3 | 24 | B | base | 127.3 | 982 | 121 | 69 | 48 | 32 | 1.00 | 39 |
| 13149 | 3 | 24 | B | after-A | 105.1 | 844 | 105 | 69 | 48 | 38 | 1.00 | 36 |
| 13149 | 3 | 24 | A | after-B | 27.2 | 125 | 30 | 24 | 3 | 2522 | 1.00 | 63 |
| 12087 | 3 | 24 | A | base | 57.4 | 371 | 46 | 24 | 3 | 2480 | 1.00 | 42 |
| 12087 | 3 | 24 | B | base | 86.7 | 792 | 121 | 69 | 48 | -7 | 0.00 | 21 |
| 12087 | 3 | 24 | B | after-A | 84.0 | 646 | 105 | 69 | 48 | -4 | 1.00 | 31 |
| 12087 | 3 | 24 | A | after-B | 23.7 | 117 | 30 | 24 | 3 | 2482 | 0.00 | 27 |
| 13162 | 28 | 708 | A | base | 155.1 | 2436 | 772 | 708 | 27 | 5475 | 0.02 | 21 |
| 13162 | 28 | 708 | B | base | 123.8 | 2448 | 797 | 731 | 48 | -635 | 1.00 | 7 |
| 13162 | 28 | 708 | B | after-A | 24.0 | 278 | 66 | 62 | 23 | 8 | 1.00 | 17 |
| 13162 | 28 | 708 | A | after-B | 18.4 | 197 | 41 | 39 | 2 | 5634 | 1.00 | 6 |
| 8849 | 30 | 712 | A | base | 135.7 | 2425 | 779 | 712 | 29 | 4968 | 1.00 | 6 |
| 8849 | 30 | 712 | B | base | 136.4 | 2556 | 800 | 733 | 48 | -668 | 0.67 | 71 |
| 8849 | 30 | 712 | B | after-A | 32.6 | 290 | 62 | 60 | 21 | -8 | 1.00 | 47 |
| 8849 | 30 | 712 | A | after-B | 17.3 | 197 | 41 | 39 | 2 | 5627 | 0.00 | 13 |
| 8981 | 35 | 747 | A | base | 147.7 | 2451 | 815 | 747 | 33 | 4970 | 0.00 | 7 |
| 8981 | 35 | 747 | B | base | 190.8 | 2507 | 837 | 769 | 48 | -666 | 1.00 | 62 |
| 8981 | 35 | 747 | B | after-A | 24.0 | 256 | 63 | 61 | 17 | -10 | 0.00 | 31 |
| 8981 | 35 | 747 | A | after-B | 35.0 | 230 | 41 | 39 | 2 | 5626 | 1.00 | 42 |

From the `base` state, B against A:

| Task | Crates | Wall B/A | CPU B/A | Units B/A | Wall B − A s | CPU B − A s |
|---|---|---|---|---|---|---|
| 13171 | 2 | 1.69 | 3.73 | 2.21 | +45.9 | +632 |
| 13200 | 2 | 2.69 | 4.60 | 3.53 | +39.4 | +490 |
| 13149 | 3 | 5.15 | 5.79 | 2.63 | +102.6 | +812 |
| 12087 | 3 | 1.51 | 2.14 | 2.63 | +29.3 | +421 |
| 13162 | 28 | 0.80 | 1.01 | 1.03 | -31.3 | +12 |
| 8849 | 30 | 1.01 | 1.05 | 1.03 | +0.7 | +130 |
| 8981 | 35 | 1.29 | 1.02 | 1.03 | +43.1 | +56 |

- **Small selections: B was slower**, by 1.5 to 5.2 times in wall time and 2.1
  to 5.8 times in CPU, and also in the `after` states (wall 2.0 to 3.9 times,
  CPU 4.7 to 6.9 times). It built all 48 library test programs against A's 1 to
  3.
- **Large selections** (13162, 8849, 8981: 28 to 35 crates): from the base, B
  used 1.01 to 1.05 times A's CPU. The wall times of 13162 and 8981 differ in
  contention (one arm near 0, the other 1.00), so they are no finding; 8849's
  are level. In the `after` states, where each arm built on the other's target,
  B used more on all three: 1.1 to 1.5 times A's CPU (from 256 against 230 CPU
  s to 290 against 197), and built 62 to 66 units against 41.
- **Disk.** From the base, A added 1.5 to 2.5 GB on the small selections and
  5.0 to 5.5 GB on the large ones. B added next to nothing, because its
  programs replace the base's at the same paths.

## What stays unshared without a switch

In experiment 1, with B built first, A built again every covered program of the
four small branches (12 of 12, 8 of 8, 24 of 24, 24 of 24), and 39 of 708, 712
and 747 on the large ones. So a small task verify shares no test program with a
merge verify, and these large ones share 669, 673 and 708. Leaf θ (task 12936)
should expect it.

## How far it carries

- **Noise.** The builds ran at low priority beside production verifies, one run
  per cell, at load averages up to 159. CPU and units are firmer than wall
  time, but CPU time itself rises with load. In every small step of experiment
  2, B's build started under more load than A's, so those ratios may overstate
  the gap, most of all at step 5, whose 3.01 CPU ratio is from builds started
  at loads of 159 (B) and 55 (A). In steps 1, 5 and 7 the unit counts (72 to 87
  against 32 to 52) show that B did more work whatever the load.
- **How stale a real lane is.** verify-trial's ledger has 120 task verifies
  whose debug build ran as its own step, from 2026-12-25T09:25Z to
  12-30T02:11Z, all in one lane: 57 workspace, 39 of 27 to 39 crates, 24 of 2
  to 5 crates. For those 24, `affected_crates` from the lane's previous
  verified head to the new one gives all crates in 11 and 28 to 39 in 10 (like
  steps 1, 5 and 7), and 2 or 3 in 3 (like steps 2 and 3). This is an upper
  bound on what cargo rebuilds: it answers "all" for some files cargo never
  compiles.
- **The workstation,** whose lanes are seeded from a warm base that follows
  main, was not measured. A lane closer to its branch's own main has less for B
  to rebuild.
- **Stopped short.** Experiment 1 was stopped before its eighth branch (5588),
  and experiment 2 was cut to eight heads, both by ruling esc-12927-2.

## An option for Leo, not built

Switch only large selections. CPU was 0.99 to 1.08 times on the large steps of
experiment 2 and 1.01 to 1.05 from the base on the large branches of experiment
1, the lane would not grow by the 5.0 to 5.5 GB that a large `-p` selection's
variants take, and the test programs that now differ from the merge verify's
would be shared. Alternating small `-p` verifies with large `--workspace` ones
in one lane was not measured. The nearest rows are experiment 1's `after`
states, both builds at one head, and there a large `--workspace` build cost 1.1
to 1.5 times the CPU of a large `-p` one ("Large selections" above).

The rows and the driver are not in the repository; these tables are the record.
