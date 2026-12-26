---
name: flat-problem-against-trials
description: "Check a change to how a solve's part is turned into one flat problem for the solver's own arithmetic (docs/prds/solve-on-the-core.md 5.6, leaf κ₁: crates/reify-eval-instances/src/flat_problem.rs and flat_problem/), or to the solver pieces that bound and refute such a problem (crates/reify-constraints: derive_domains, the domain tables, hc4, interval, the trial value map), against trials on the real engine: each constraint the flat problem holds evaluates to the engine's measure, no counting constraint is lost or wrongly taken as plain, and no bound, range or refutation cuts off a value that fits. Use when a change touches crates/reify-eval-instances/src/flat_problem.rs, flat_problem/{outcome,reach,resolve,assemble}.rs, problem_formulas.rs, formulas.rs or adapter/unbuilt.rs; crates/reify-eval-source/src/instance_making.rs; crates/reify-constraints/src/{hc4.rs,interval.rs,domain.rs,trial.rs,inequality.rs} or solver/{derive.rs,residual.rs}; crates/reify-eval-instances/tests/flat_problem/; when that test fails; when a search (leaves κ₂, λ, μ, ο of the solve plan) starts reading a part's bounds; or when asked whether a design can be told \"no value fits\" while a value fits. NOT for: which constraints count for an unknown (counts-pass-against-trials), whether the engine works a trial out right (eval-core-trial-truth), whether two ways of writing a design answer alike (instances-same-meaning), or what a search chooses among fitting candidates (the corpus)."
---

# A part's flat problem is the instance's problem, and its bounds cut off no value that fits

A design writes `auto` for a value a solve must decide: an unknown. A part is a set of an owner's unknowns that one search answers together. For a part, `flat_problem::of_part` builds one flat problem for the solver's own arithmetic: the part's counting constraints that reach the unknowns only through plain formulas, each reference resolved to a place and renumbered into one numbering of cells, with the values read before the first trial. Every other counting constraint is left out and named with why (`NotPlainBecause`).

**The property** (gate #12000, the plan's 11.1). For every small part in the families below, and every point of a small grid of values for its unknowns:

1. **The same measure.** Each constraint the flat problem holds, evaluated at the point by the solver's own arithmetic, gives the measure the engine gives for that constraint under a trial of that point.
2. **Nothing is lost, and nothing is taken wrongly.** Each constraint that counts for the part is in the flat problem or is marked not plain; one that reaches an unknown through an inner solve, a count, a made instance or a member that is not an expression is marked not plain.
3. **A bound cuts off no candidate that fits.** Every grid point that a trial shows to fit lies inside the range the flat problem's bounds give each unknown; and where those bounds say that no value fits, no grid point fits.

**The harm when it breaks.** A design is told "no value fits" when a value fits, or a search never tries the value that fits, and nothing reports it. A wrong decided value cannot come from a fault here, because a trial accepts every answer. The real search (leaf λ, #11848) answers "no value fits" only where interval arithmetic on the flat problem shows it, and no trial re-checks that answer.

**The limit.** Clause 3 is checked at grid points. It can refute a bound; it cannot prove one for every real number.

Statement S19 of the model-checking catalogue (`/home/leo/.claude/spawn-briefs/reify-model-checking-properties/catalogue.md`): "a second way of evaluating a trial agrees with the view" and "interval pruning never discards a true solution".

## What the walk found on main

On 2026-12-26, on main `c303867f93f`, the check found one fault, fixed by #13035:

**A square root in a conditional's branch was read as always evaluated.** With `let r : Real = auto`, `constraint r >= 2.0` and `constraint (if r >= 1.0 then r else sqrt(1.0 - r)) <= 4.0`, every r from 2 to 4 fits, since the root's branch is never taken. `derive_domains` refuted the part, and the engine printed "proven infeasible" for the same design. With `constraint r >= 0.5` in place of the first constraint, `derive_domains` gave r a high side of 1.0, which cut off 3.0 and 4.0. The cause was in `crates/reify-constraints/src/hc4.rs`: the forward pass gave the relation up as empty when a root's operand in either branch lay wholly below zero, and the backward pass narrowed a root's operand to its domain inside a branch that may not be taken. Since #13035, a branch that takes no value over the box drops out of the conditional's hull, which is empty only when both branches are, and the backward pass never narrows through a branch's nodes, since the condition is never contracted. A root outside every conditional still narrows its operand to its domain. Both designs are the family `root_in_a_branch`, which now walks in the gate (`gate::through_a_square_root_in_a_conditional_branch`) and in the wider walk; `cli_check_root_in_a_conditional_branch`, in reify-cli's `harness_cli_check`, holds that `reify check` never prints "proven infeasible" for the first.

The walk also showed two constraints the flat problem left out though it could take them. #13040 lifted both marks:

- **A constraint that called a function written in source was always left out**, as `MadeInstance`, since rule B's test for "may make an instance" takes any call of a source function as one that may. Since #13040 the flat problem asks a finer test beside it (`Unit::may_make_instances_looking_into_functions`, in `reify-eval-source/src/instance_making.rs`): a call is plain where its callee may make no instance, looking into the bodies, parameter defaults and signatures of the functions the unit reaches. Rule B stays as conservative as it was for its other readers. A unit the engine does not build (`adapter/unbuilt.rs::census`: a state test in a function's body, a compute call, a call it cannot resolve or tell apart), which rule B's blanket mark used to hide, is left out as `NotAnExpression`. So `twice(u) <= 30mm` is taken, and `FlatProblem::functions()` holds the callee and every function it reaches. A bound behind a function still gives no derived side: `hc4` lowers the call over a varying operand to an opaque node, and `derive_domains` gives no side for it. That is safe, since clause 1 still holds the call bit for bit.
- **An entry of a keyed collection read by key was left out as `Count`**, although nothing can change the keys. Since #13040 `Reach::enter` enters an entry as it enters a sub, below the instance that declares its keyed collection (`Reach::keyed_holder`): a value where the part cannot reach it, `Guarded` under a guarded collection, entered otherwise. A key step under a member that is no declared keyed collection stays `Count`, an answer no design reaches (see "Not covered"). A braces `auto` of an entry passes on its writer's unknown, which the flat problem now places by the cause follower's own writer (`cause_follow::writer_below`). An entry the part reaches stays unentered in the counting (#13050).

Two things the walk showed that break no clause, recorded because a consumer of the flat problem meets them:

- **A constraint that is undetermined for a cause the part cannot affect is held with an undefined value.** The solve's acceptance leaves such a constraint out and accepts the candidate; the solver's own acceptance (`leaf_verdicts`) never accepts a point there. Interval arithmetic treats the undefined value as opaque, so no bound or refutation comes of it. A step that judges points by the solver's arithmetic alone (leaf ο, #11855) must not read that as "does not fit". The shared design "a parameter with no value, through a let" and `places`' "an element past the end of a fixed count" are the cases.
- **`let pf = present(self.fan)` cannot be read under `and`** on the second output ("and left operand must be Bool, got `Fan`"). The design that needed it reads `if pf then 9mm else 20mm` instead.

## Run it

```
cargo test -p reify-eval-instances --test flat_problem
```

Seven gate tests, one per family. `cargo` is the trampoline on PATH (`CLAUDE.md`, "Canonical build path"). On 2026-12-26, at a load average of 140 on 32 cores, the test binary alone, run through `scripts/canon_run.py exec`, took 26.0 CPU-seconds (20.1 s of wall time) for the seven in the dev profile; `gate::through_a_square_root_in_a_conditional_branch` alone took 1.4 CPU-seconds (2.3 s of wall time). A passing run prints nothing but the test names; a failing test prints every broken design with its source written with `auto`, the part, the point and both sides' answers. Add `-- --nocapture` for one line per design with what it reached and a total per family, which is what to read when a count is in question.

The **wider walk** is the same families with each of the owner's unknowns over more values (`Design::widened`: every midpoint of adjacent values and a step beyond each end): seven `#[ignore]`d tests in `wider.rs`. The offline deep-test lane runs them in release after merges: they are the fourteenth atom of its heavy filterset (`scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`; DA6 of `docs/prds/offline-deep-test-lane.md` has the measured margin). To run them by hand, and nothing else that is ignored:

```
cargo test -p reify-eval-instances --test flat_problem -- --ignored wider:: --nocapture
```

98.7 CPU-seconds (78 s of wall time) for the first six in the dev profile on 2026-12-26. The seventh, `wider::through_a_square_root_in_a_conditional_branch` (#13035), took 2.0 CPU-seconds (2.3 s of wall time) alone in the dev profile, the test binary run through `scripts/canon_run.py exec` at a load average of 142; it has no release figure. In release, each of the first six alone with the test binary run directly, at a load average of 104:

| Test | CPU-seconds | Wall |
|---|---|---|
| `wider::where_a_reference_names_a_place` | 3.0 | 4.5 s |
| `wider::across_units` | 1.4 | 2.9 s |
| `wider::over_one_two_and_three_unknowns` | 22.8 | 35.6 s |
| `wider::beside_a_constraint_that_is_not_plain` | 4.7 | 6.2 s |
| `wider::by_the_shape_of_a_bound` | 4.0 | 5.5 s |
| `wider::over_the_counts_pass_designs` | 7.8 | 10.1 s |

43.6 CPU-seconds together, against the heavy tier's 720 s floor. A test's cost is one fresh host per combination of its designs' values, so three unknowns over a widened grid dominate.

## What it does

Code: `crates/reify-eval-instances/tests/flat_problem/`. It shares the design builder, the loader and the trials of the counts-pass check (`tests/counts_pass/{design,program,trials}.rs`) and walks that check's seven families beside its own.

**The flat side is a probe** (`probe.rs`). A flat problem can only be built inside a solve's body. A probe kind stands at every instance's `solves` and, before any trial, builds through the public solve seam the flat problem of each group of its instance's unknowns, and of each single unknown of a group of two or more (a part short of its group). It answers them as built and decides nothing. The test reads its report at `<owner>/solves` of the design written with `auto`.

**The judge never reads a flat problem.** It is two things, and a difference between them is reported under its own heading:

- *The literal form* (`literal_form.rs`). For each combination of the owner's unknowns' values, a fresh host of the instance and solve kinds is given the source with a literal written in each slot, and asked every constraint at or below the owner with its state and its measure (`Host::measure`). An unknown below the owner stays `auto`, and the reference decides it from the values the design lists.
- *The trial, as the reference opens one* (`trial_side.rs`). At every combination of a group's values the probe opens a trial (`Trial::supposing`) and walks the part asking measures (`trial_walk::walk_part`, in `crates/reify-eval-instances/src/trial_walk.rs`), the calls `reify-eval-solve`'s `trials.rs` and `acceptance.rs` make. The grid reaches the probe as a snapshot input (`grid.rs`). A part short of its group is not walked.

**The solver's arithmetic** (`solver.rs`) is `reify-constraints`' public pieces, on the flat problem alone: the value map at a point (`fold_dependent_cells`, cross-checked against `build_trial_values` over every value either holds), each comparison of a constraint's connective spine with both sides, whether the solver accepts the constraint (`leaf_verdicts`), the domains `derive_domains` gives, and the part's box contracted by the problem's constraints through `hc4`.

**What each clause holds.**

| Clause | The claim, at every point | Where |
|---|---|---|
| 1 | a constraint the flat problem holds is read satisfied by the engine exactly where the solver accepts it; where the engine measures it, the flat constraint has as many comparisons and each difference is the engine's to the bit; against the trial, each comparison's two sides to the bit; the engine never reads it absent | `same_measure.rs`, `trial_side.rs` |
| 2, lost | a constraint whose state or measure differs between two points that differ in one unknown of the part, and every verdict the trial's walk reads, is taken, left out, at or below an unentered instance, or an element of a forall block left out | `accounted.rs` |
| 2, taken wrongly | a design of this check's own families states, per part, exactly which constraints are left out and why and which instances are unentered (none, by default); clause 1 fails a constraint taken that moves by a route the flat problem did not follow | `accounted.rs`, `case.rs` |
| 3, which points fit | every constraint the flat problem holds is satisfied, or is one the trial leaves out as the solve's acceptance does (undetermined, or of undetermined presence, where the part can affect no place its gap starts at). This holds every point a trial accepts and more: the bounds come from the plain constraints alone | `fitting.rs` |
| 3, bounds | a refutation, sides that cross, an empty integer range or an empty contraction mean that no point fits; each derived side holds every fitting point, an open side never equal to one; each integer range holds it; the contracted box holds it. No tolerance is added | `bounds_hold.rs` |
| 3, ranges a search is handed | a fitting point inside an unknown's base box lies inside `clamp_box` under each policy and inside `seed_box` | `composed.rs` |

Each family names the counts its walk must keep above zero (`families/mod.rs`, `must_reach`): comparisons compared, a fitting point on a derived side, one inside, a point that does not fit outside, a refuted part, a constraint left out for each reason, a part short of a group, a part of three, a function a flat problem holds. A family whose designs stop reaching what it is about fails.

## The families

The normative copy is the head comment of each module of `families/`. This is its summary. A grid puts values inside, on and outside each bound.

| Family | What it varies | Designs |
|---|---|---|
| `places` | each way a reference names a place: a call-form and a braces argument; a default; a default that braces give another value, by an expression of the unknown and by a value in another unit; the writer's name read by a braces constraint, the writer below the owner and outside it; elements and the count of a collection the part cannot affect, an element past the end; keyed entries read by key, the part unable to reach them, an entry given an expression of the unknown in braces (a dependent cell), and an entry given the unknown in braces (the writer's unknown); a member one and two levels down, an `auto` argument passed on two levels; one `let`, two, and a `let` holding a comparison; a named function of the unknown calling another, and one with a `let` in its body | 18 |
| `units` | a `Real` factor with a limit in cm and a bound in m; a dimensionless unknown times a length; a sub's default in cm read as a value; an integer times a length; an equality pinning to a value in cm | 5 |
| `unknowns` | three unknowns tied by one constraint; two in one constraint with different weights; separate groups; three with a constraint tying two; two value places in one constraint; one default formula run at two subs | 6 |
| `not_plain` | a constraint left out beside plain ones, for each reason: an inner solve; a count; an instance made inline, behind a named function, and inside a named function's body whose result is a value; a presence read; a named function the engine does not build, a state test in its body; a guard the unknown moves, an entry the part reaches of a keyed collection under a guard, a link read present and one read absent; a forall block; another unknown | 14 |
| `bounds` | two-sided, strict, pinned by `==`, through a product, through a sum of two unknowns, an integer both sides, a boolean, sides that meet at the one value that fits, constraints that contradict, a strict integer bound at a half, a disjunction, an implication, a negation, a branch the unknown chooses | 15 |
| `shared` | the counts-pass check's seven families, as they are | 36 |
| `root_in_a_branch` | a square root in a conditional's branch, not taken and taken at some points only | 2 |

## Shown to fail

Each variant was applied to the product source as a scratch change on the branch that added the check, based on main `c303867f93f`, and the gate was run; the tracked files were clean before and after each. The script that applies them is kept outside the repository: `/home/leo/.claude/spawn-briefs/reify-formal-verification/s19-flat-problem/scratch-breaks/run.py` (`FLAT_PROBLEM_WORKTREE=<worktree> run.py <name>|all`; exact string replacements, refused when one has drifted, a 30-minute limit that kills the process group, restore on exit). The last sweep of all fifteen is `sweep-2.out` under `/home/leo/.claude/fleet/sessions/gate-reify-12000-2870848/evidence/breaks/`. All fifteen fail the gate. Since #13035 the script's strings for the two `hc4.rs` variants, `sum-bound-narrowed` and `hull-takes-the-second-branch`, no longer match the source, so it refuses them; the coverage record says how their equivalents were applied. The last six rows, added by #13040 (the sixth by its review amendment), are not in the script: each was applied by hand on the branch `task/13040`, based on main `00bd4549089`, and restored with `git checkout`; all six fail the gate, so all twenty-one do.

| Broken variant | Caught by |
|---|---|
| `braces-read-as-the-default`: `problem_formulas.rs`, a member that has a default is recorded by its default's unit whatever its declarer wrote | clause 1, both judges, in `places`: with `w = u * 2` written in braces over the default `t + 10mm`, at u = 4 mm the engine reads `self.d.w >= 12mm` violated (w is 8 mm) and the solver accepts it (w read as 14 mm) |
| `two-references-one-cell`: `assemble.rs`, every reference of a unit is given the id of its first reference's place | clause 1 in all six families, and clause 3 |
| `millimetres-read-as-metres`: `assemble.rs`, a value read before the first trial is scaled by a thousand | clause 1 in four families ("Le of 0.0075 m and 20 m … by the solver's arithmetic, -0.0125 m by the engine"), and clause 3 |
| `count-taken-as-plain`: `resolve.rs`, a count the part can affect is read as a value | `not_plain`: the probe's solve answers "cycle", since reading that count before the first trial reads the unknown itself; reported as "could not be walked", and the family's "left out: count" stays at zero. The engine guards this one on its own |
| `guarded-taken-as-plain`: `resolve.rs`, a constraint under a guard the part can affect is taken | clause 1 ("the flat problem holds a constraint the engine reads absent") and the design's statement, in `not_plain` and `shared` |
| `inner-solve-left-out-unnamed`: `resolve.rs`, a constraint that reaches an inner solve is dropped with no name | clause 2, lost, by the trials and by the walk's verdicts, in `shared` and `not_plain`; and the design's statement |
| `product-bound-halved`: `interval.rs`, the bound a product gives its factor is halved | clause 3 in four families: a part whose sides meet at 10 mm is refuted though 10 mm fits; 5 mm is cut off by a high side of 3.75 mm |
| `sum-bound-narrowed`: `hc4.rs`, the bound a sum gives one addend takes the other away twice | clause 3 in five families, by the contracted box, which `derive_domains` does not keep |
| `undefined-input-refutes`: `derive.rs`, a problem holding an undefined value is refuted | clause 3 through the fit rule of `fitting.rs` alone: the trial accepts points the refutation denies |
| `hull-takes-the-second-branch`: `hc4.rs`, a conditional's enclosure is its second branch | clause 3 in `bounds`, "a branch the unknown chooses" |
| `repeated-unit-applied-once`: `resolve.rs`, a second constraint that runs a unit already taken is dropped | clause 2, lost: `Asm.q/constraint[0]`'s measure moves with u and the walk reads its verdict |
| `trial-map-empty-without-cells`: `trial.rs`, `build_trial_values` starts from an empty map where there is no dependent cell | clause 1, the value map, in five families |
| `closed-side-stepped-inside`: `domain.rs`, a closed side is stepped inside | clause 3, the composed ranges, in five families |
| `open-upper-integer-floored`: `domain.rs`, an open upper integer side is rounded with `floor` | clause 3 in `bounds`: "its integer range is empty, yet n = 5 fits" |
| `disjunction-as-conjunction`: `assemble.rs`, an `or` of a measure is rebuilt as `and` | clause 1 and clause 3 in `bounds`, "a disjunction" |
| `callee-bodies-not-looked-into`: `instance_making.rs`, the finer test checks no reached function's body or parameter defaults, only its signature | the design's statement in `not_plain`, "an instance made inside a named function's body": the part leaves out nothing where the design states `Asm/constraint[2]` `MadeInstance` |
| `functions-not-gathered`: `assemble.rs`, the taken constraints' functions are not gathered | clause 1, both judges, in `places` and `shared`: each comparison through a call is undefined by the solver's arithmetic; and "a function a flat problem holds" left at zero in both |
| `engine-refused-unit-taken`: `resolve.rs`, the census check is dropped | the design's statement in `not_plain`, "a named function the engine does not build": the part leaves out nothing where the design states `NotAnExpression` |
| `reached-keyed-entry-read-as-a-value`: `reach.rs`, the keyed arm answers a value without asking what the part reaches | `places`, the cell and alias keyed designs: "`M/solves` answers no report: Ok(Failed(Cycle))", since the entry's member reads the unknown before the first trial |
| `keyed-entry-writer-unplaced`: `cause_follow.rs`, `writer_below` answers none for an element | the design's statement in `places`, "a keyed entry given the unknown in braces": both constraints left out as `InnerSolve` at `M.vents["a"].w` |
| `keyed-collection-guard-unread`: `reach.rs`, `enter` skips the guard check where the last step is a key | the design's statement in `not_plain`, "a keyed collection under a guard": the part leaves out nothing where the design states `Asm/constraint[2]` `Guarded` |

The seven before the last six are the mutations an adversarial review of the check proposed. It traced each through the check as first built and found none would fail it; the claims and designs that now catch them were added for it.

## Reading a failure

A failed family prints each broken design: its name, each broken claim with the part and the point, and its source written with `auto`. The source can be saved as a `.ri` file to replay. The panic ends with "the walk left these counts at zero: [...]"; an empty list there means no count was left at zero.

**After a change of your own.** The check was green at the commit the coverage record names. So a design that fails with your change and not without it shows a fault of the change, not of the check: confirm by running the check on the tree without the change if you did not see it green first. Read the clause 1 lines first. A constraint that evaluates wrongly also moves the bounds derived from it, so clause 3 lines on the same design usually follow from the clause 1 break and are not a second fault.

- **"`<constraint>`: the engine reads it S; the solver accepts it: b"**, **"comparison k (… ) differs by A by the solver's arithmetic, B by the engine"**, and the same with "the trial": clause 1. The flat problem evaluates a constraint otherwise than the engine. When the change touched the module, suspect what it does to a constraint on the way: which place a reference resolves to (`resolve.rs`), the renumbering, a value read before the first trial, or the constraint rebuilt from its measure, its comparisons and the `and`, `or`, `implies` and `not` between them (`assemble.rs`). Values print in SI.
- **"build_trial_values gives … where the fold gives …"**: the solver's two ways of building its value map differ.
- **"the flat problem holds a constraint the engine reads absent"**: a constraint under a guard, or a link read absent, was taken.
- **"`<constraint>` varies with it (…) but is neither taken nor left out"**, **"the trial's walk of the part reads `<constraint>` … but it is neither taken nor left out"**: clause 2, lost.
- **"leaves out […], where the design states […]"**, **"cannot enter […]"**: the split differs from what the design states. Read the design's meaning before touching the statement: a statement is never changed to what the module printed.
- **"derive_domains refutes it (narrowing `<constraint>`), yet … fits every constraint taken"**, **"the contraction empties its box"**, **"the sides of `u` say no value fits"**: a false "no value fits".
- **"`u` = … is cut off by the low (high) side closed (open) …, N representable steps away"**, **"outside the integer range"**, **"lies outside the contracted box"**, **"lies outside clamp_box(…) …, inside the base box"**: a bound cuts off a value that fits. A small N is a rounding step: keep the case and report it; the check adds no tolerance.
- **"the trial and the literal form differ"**: not this property. The engine answers a trial otherwise than the same design with the value written: `eval-core-trial-truth` and `instances-same-meaning` are the checks to run.
- **"could not be walked"**: a literal program does not compile, a host's core reported of itself, a measure cannot be asked, or the probe answered no report. "`X/solves` answers no report: Failed(Cycle)" means the probe's body failed while it built flat problems before any trial: `of_part` read a place that reads the part's own unknown, which is a resolution fault when the change touched the module.
- **"the walk left these counts at zero"**: no wrong answer, but the family no longer reaches what it is for. Find out why before touching `must_reach`.

**A finding stays a finding.** If the code on main breaks the property, do not weaken a design, a claim or a tolerance, and do not fix the product in the same breath. Report the printed design, search the task store for its owner, and bring it to Leo. A fault that must wait for its fix goes in a family of its own, walked by a test ignored for the task that fixes it, as `root_in_a_branch` was, until #13035.

## Relation to scenario V6 and to the counts pass

Scenario V6 (`crates/reify-eval-instances/tests/corpus_runner/flat_problem_scenarios.rs`) compares each corpus part's flat problem with a trial at points the problem's own derived domains give. This check walks small shapes instead of the corpus, at a fixed grid inside, on and outside each bound, which a wrong bound cannot move; it judges by the literal form too, which shares nothing with the instance crate's reading of what counts; and it holds the bounds themselves, which V6 only uses.

The counts-pass check holds that the relation lists every constraint an unknown can affect. This check takes that relation as the crate reads it, and holds what the flat problem makes of it. A constraint the relation misses shows here as "lost" only where its state or measure moves on the grid.

## Coverage record

Last confirmed on 2026-12-26 on the branch `task/13040`, based on main `00bd4549089`, after that branch lifted the function and keyed-entry marks (`instance_making.rs`, `flat_problem/{reach,resolve,outcome}.rs`, `adapter/mod.rs`, `cause_follow.rs`): all seven gate tests and all seven wider tests passed, with every count each family must reach above zero. The five variants that branch added were applied by hand and each failed the gate as its row says; none of the earlier fifteen was re-run there. A review amendment on the same branch then added the `not_plain` design "a keyed collection under a guard", with the variant `keyed-collection-guard-unread`, changing no product file. After it all seven gate tests and the wider `not_plain` walk passed; the other six wider walks were not re-run. The variant, applied by hand, failed the gate as its row says. Before it, on the branch `task/13035`, based on main `1023907d0df`, after that branch's fix to `hc4.rs`, the only covered file it changed: all seven gate tests and all seven wider tests passed. Of the variants above, only the two in `hc4.rs` were re-run there, each applied by hand as the equivalent of its drifted string and restored after: a conditional's enclosure taken as its second branch only failed `gate::by_the_shape_of_a_bound` ("a branch the unknown chooses" refuted, though r = 2.0 fits), and the bound a sum gives one addend taking the other away twice failed the gate in five families by the contracted box (`units`, `bounds`, `not_plain`, `places`, `unknowns`). A review amendment on the same branch, rebased onto main `a74a7a15ecd`, then routed every value the backward pass reads through one checked helper (`taken`), changing no rule; after it all seven gate tests and all seven wider tests passed again, and the sum variant, applied by hand at the Add arm's new spelling, failed the same five families. The hull variant's line was untouched by the amendment and was not re-run after it. The other thirteen were last applied on the branch `task/12000-flat-problem-check`, based on main `c303867f93f`, and were not re-run. On main, the sync commit is the merge that landed `task/13040`, `git log -1 --format=%H --grep='^Merge task/13040' main`. The check describes:

| Crate | What |
|---|---|
| `reify-eval-instances/src/flat_problem.rs`, `flat_problem/{outcome,reach,resolve,assemble}.rs` | the module: what counts for a part, how each reference is resolved, what is plain, the one numbering, the values, the rebuilt measure |
| `reify-eval-instances/src/problem_formulas.rs`, `formulas.rs` | which unit a member or a constraint runs, as a problem records it |
| `reify-eval-source/src/instance_making.rs` | whether a unit may make an instance, looking into the functions it reaches |
| `reify-eval-instances/src/adapter/unbuilt.rs` | the units the engine does not build, which the flat problem leaves out |
| `reify-constraints/src/solver/derive.rs`, `domain.rs` | the derived sides, integer ranges, composed ranges and the refutation |
| `reify-constraints/src/hc4.rs`, `interval.rs`, `inequality.rs` | the contraction and its interval arithmetic |
| `reify-constraints/src/trial.rs`, `solver/residual.rs` | the solver's value map at a point and its acceptance of a constraint |
| `reify-eval-solve/src/acceptance.rs` | the rule for a verdict the acceptance leaves out, which `fitting.rs` mirrors |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/13040' main)" -- crates/reify-eval-instances/src/flat_problem.rs crates/reify-eval-instances/src/flat_problem crates/reify-eval-instances/src/problem_formulas.rs crates/reify-eval-instances/src/formulas.rs crates/reify-eval-source/src/instance_making.rs crates/reify-eval-instances/src/adapter/unbuilt.rs crates/reify-constraints/src/solver/derive.rs crates/reify-constraints/src/domain.rs crates/reify-constraints/src/hc4.rs crates/reify-constraints/src/interval.rs crates/reify-constraints/src/inequality.rs crates/reify-constraints/src/trial.rs crates/reify-constraints/src/solver/residual.rs crates/reify-eval-solve/src/acceptance.rs
```

On a branch whose history does not hold that merge yet, the inner command names no commit and git answers "bad revision": the record then describes the branch's own base. If the diff prints anything, read it against this record before trusting a pass. Move the sync commit forward only after you have confirmed, at the new commit, that the families still reach the code that changed: the check passes, every count is above zero, and for a change to a rule the variant for that rule above still fails. `/maintain-formal-verification-skill` does that as a pass of its own.

## When a change is intended

- **A search starts reading a part's bounds** (κ₂ #11847, λ #11848, μ, ο #11855). Hold the function the search really calls. Today `solver.rs` contracts the part's box through the public `hc4` module with a classifier of its own (an auto a box variable, a dependent cell varying, anything else fixed) and restates the solver's crate-private acceptance slack (`ORDER_SLACK`, `1e-12`). When a search's own window or refutation function exists, call it in clause 3 and delete the adapter.
- **A new reason a constraint is not plain, or a new route that is plain**: add a design to `not_plain` or `places` with its statement, write a variant of the module that takes the route wrongly, show the design catches it, and add a row above.
- **A constraint that was left out becomes plain**: the shared designs that reach it then hold it by clause 1. Confirm their counts move as expected. #13040 did this for a named function of values and a keyed entry read by key: the shared designs "a named function of a value" and "a named function ignoring its argument" are now taken whole, each holding one function, and `places` and `shared` must reach a function a flat problem holds.
- **A ruling changes what the acceptance leaves out**: change `fitting.rs` and its head comment together, and say in the commit which ruling.
- **Cost**: a design costs one fresh host per combination of its owner's values, plus one for the probe. Keep three unknowns to three values each in the gate.

## Not covered

- **Every real number.** Clause 3 is held at grid points.
- **A value place whose value an inner solve decides.** The probe stands at every instance's `solves`, so on its host no unknown below the owner is decided, and such a place reads undefined there, where a real solve would read the decision. No design relies on one. A constraint that reaches an inner unknown the part can affect is left out by structure, and that is covered.
- **Points outside an unknown's base box** (for a length, below a micrometre or above ten metres) are held to the derived sides and not to the composed ranges: whether a search reaches them is the range setting's matter.
- **The searches' own windows.** No search is built yet; the contraction held here is the test's adapter over the public `hc4`.
- **`Int` and `Bool` unknowns in `build_trial_values`.** It writes every auto as a scalar, which no such auto holds, and the integer search folds its own map.
- **The acceptance's other outcomes.** `fitting.rs` mirrors only the rule for a verdict left out. A point that a structure read, a failed verdict or an inner decision turns down is still held to the bounds, which makes the claim stronger, never weaker.
- **Two valid indices of one list.** Every element of a list sub is the same definition with the same arguments, so reading one for another cannot show.
- **A bound behind a function.** A call of a source function over a varying operand is opaque to `hc4` and gives `derive_domains` no side, so clause 3 holds no side derived through one; clause 1 holds the call's value.
- **A keyed entry the part reaches is not entered in the counting.** `Reach::counting` enters single subs only, so such an entry is listed unentered and its own constraints are not listed for the part. Entering it is owned by #13050.
- **A keyed collection's `count` read.** Only an entry read by key is entered. A constraint reading `vents.count` of a `Keyed<Vent>` is left out as `NotAnExpression`, at the constraint itself, with or without #13040's census check (measured on the branch `task/13040` with a scratch design in `places`, not kept); no family holds it. Resolving it is owned by #13050.
- **A key step under a member that is no declared keyed collection.** `Reach::keyed_holder` answers `Count` there, but no design reaches that answer, so a variant that drops its `ChildInstances::Keyed` test survives the gate. The fallback is defensive. The one such source shape found, a `List` sub read by key (`vents["a"].w` with `sub vents : List<Vent>`), compiles, but its constraint is left out as `NotAnExpression` at the constraint itself, so its read never reaches `Reach::enter` (measured on the branch `task/13040` with a scratch design in `not_plain`, not kept).
- **Geometry, ports, connects, placements, purposes, objectives**: no design writes one. An objective is no part of a flat problem.
- **A made instance no relation place names** is invisible to the trials' enumeration, which also stops four levels below the owner and at four elements (inherited from the counts-pass check).
