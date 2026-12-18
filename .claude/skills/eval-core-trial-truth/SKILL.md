---
name: eval-core-trial-truth
description: "Check a change to how the new evaluation core (crates/reify-eval-core) opens a view, answers a read through it and tells the opener whether the answer depended on what was supposed, against its promise that a trial is the truth about the supposed design. Use when a change touches a file listed in its coverage record (coverage.toml beside this skill: the view, read-through-a-view, level and dependence code of crates/reify-eval-core/src, and the edited snapshot, reference interpreter, probe and toy kinds of the test bed; tests/infra/test_skill_coverage_records.sh fails until the record is re-confirmed) or tests/eval_core/trial_truth/; when that test fails; or when asked whether a solver can accept a candidate on a picture of the design that the real design does not match, or whether the dependence flag can be wrong. NOT for: a view inside a view (tests/eval_core/nested_views.rs, task #11251), a stored view-opener found on another core's store or under another kind version (use eval-core-store-validity), stale answers after an edit in general (use eval-core-snapshot-function), the old engine (crates/reify-eval), a real solver or the instance layer."
---

# A trial is the truth about the supposed design (the evaluation core)

**The property.** For every snapshot, substitution and path: what a body reads through a view equals the answer in the design where the supposed places hold the supposed values; each read's flag says what contract 6, "What "depended" means", gives, and a read flagged "did not depend" gives the surrounding state's answer; and once a solve decides, the real design gives at every path what the trial of the decided values saw. (Contract 6; statement T3 of the model-checking catalogue.)

**The harm when it breaks.** A solver accepts a candidate on a picture of the design that the real design does not match, and nothing reports it.

A **view** is the core's what-if: a body calls `cx.suppose(substitution)` and reads through the handle. The node that opens it is its **opener**. A solver tries each candidate through a view; each try is a **trial**. Each read through a view returns `Viewed { outcome, depended }`; `depended` is the **dependence flag**.

The check is a bounded exhaustive enumeration on the real crate through its public interface, judged by fresh cores that answer an edited snapshot. It is not a model and not a proof: a pass covers the designs, substitutions, reads, routes and bounds below and nothing else. It enumerates designs, substitutions and paths because those are what the property quantifies over. It can be exhaustive because, on the toy kernel run to rest, what a view read gives is decided on the calling thread from the snapshot, the substitution, what was read before and what the store holds. No verifier that runs on Rust is installed on this host, and a hand model of built code would only show that the model is right.

It complements three checks that are already there. The random-sequence test (`sequences::g0`) makes the same comparisons on random designs with two fixed probe shapes (`sequences/edited_trials.rs`, `sequences/dependence.rs`). `tests/eval_core/nested_views.rs` pins the rule for a view inside a view by named tests. The store-validity walk (skill `eval-core-store-validity`) checks where a stored view-opener is found.

**Shared files.** A file can be in the coverage records of several skills (`.claude/skills/*/coverage.toml`), and the gate names every record that lists a changed file. For a change to one, follow each skill the gate names, and where you cannot tell which skill's rule a change touches, run each check: a change to the level a lookup or a body carries is this skill's; a change to what a lookup follows in the store or how it checks a record is the store-validity skill's as well.

## Run it

```
cargo test -p reify-eval-core --test eval_core trial_truth:: -- --nocapture
```

Thirty tests: twenty walks and ten wrong kinds. The filter also runs the twenty-two unit tests of the check's own pieces. About 9,700 cases, 45,000 trials and 354,000 reads judged, 325,000 of them against an edited snapshot; 4,000 solves that decide and 1,250 where no candidate holds. After the build, in the dev profile, a passing run took about 150 CPU-seconds (146 with the twenty walks, task 11592), and between 70 seconds and 9 minutes of wall time on 32 cores at load averages between 130 and 230 (2026-12-09). `cargo` is the trampoline on PATH (see `CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line per walk with what it reached. A walk that fails keeps the first failure of each check and goes on, so one run shows every check a change breaks.

To run one walk, give its test's name, for example `trial_truth::gate::a_solve_s_trials_over_a_guard_on_trial_are_the_truth_about_the_decided_design`.

The wider walks are the same template families walked further, in `crates/reify-eval-core/tests/eval_core/trial_truth_wider.rs`; "What the gate narrows, and the wider walks keep" says how far. They are `#[ignore]`d, so the gate skips them. The offline deep-test lane runs them in release, after merges and at idle priority: they are the eleventh atom of its heavy filterset (`scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`). Run one by hand for a change to the covered code that you want checked harder:

```
cargo test --release -p reify-eval-core --test eval_core trial_truth_wider::<test name> -- --ignored --nocapture
```

In release under nextest on 2026-12-10, all seventeen tests ran in one invocation on the main host at nice 10, loadavg1 198.3 before and 173.0 after. Each took 8 to 162 s, and the run 162 s of wall time in all. The three slowest were the cells family as a solve family (4,944 cases, 162.1 s), the instance family as a probe family (6,120 cases, 138.9 s) and the cells family as a probe family (3,072 cases, 129.6 s). Cases per family, as a probe family and as a solve family: cells 3,072 and 4,944; guard 4,824 and 2,592; count 2,808 and 1,512; call 3,792 and 1,872; failure 3,672 and 387; instance 6,120 and 612; an opener inside an instance 3,468 and 432; shape 468 and 900; an opener met under the trial 468.

The budget, `WIDER_CASES_AT_MOST` in `extents.rs`, is 6,500 cases. An earlier run that day had a budget of 15,000 and a wider narrowed extent, at loadavg1 266.9 before and 214.5 after. It put six tests over 720 s, the cells solve walk (14,400 cases) at 1,033 s. The largest walk it kept within 720 s had 7,200 cases, and none of 8,280 or more stayed within it. Wall time ran from 35 to 59 times CPU time in that run, and about 5 times in a run at loadavg1 145, so a test's time depends on the host as much as on its cases. Planning ran the cells, guard, count and call walks before any narrowing, and each was still running past 580 s of wall at loadavg1 190 to 360. `walk::cases` puts their whole extents at 28,000 to 1.2 million cases. By hand on 2026-12-09, each alone in release and before any narrowing, the shape family took about one CPU-second as each kind of family, the failure family 7 and 20, the opener-met family one, and the family of an opener inside an instance about 7 and 23, cargo's own included. The margin against the heavy tier's per-test ceiling is recorded in DA6 of `docs/prds/offline-deep-test-lane.md`, the normative copy of the ceiling argument.

## Which views have a meaning, and what a failure is

Leo's rulings of 2026-12-08 (contract Part C, "One rule for every view"; `docs/evaluation-core-ruled-examples.md`, 1.2 and 1.4):

- "A view supposes only places that read its opener" is a duty on kinds, which the core does not check. Meaning is defined only for a view that keeps it: one that supposes only places that take its opener's answer, as a solved part takes its solve's.
- For a view that breaks it, the engine follows the same rule and gives the same answers as a fresh engine in any order: "The standing checks keep their footing."
- The test probe (`tests/eval_core/probe.rs`) cannot keep it: its answer is a log, which no place can take.
- That an opener reached again under its own view answers "cycle" is what the engine does, and is not settled as meaning.

So every family is walked as one of two kinds, and every failure prints, on its second line, which of four things it is. `mismatch.rs::grade` is the one place that decides. The names below are the first words of what a failure prints.

| A failure of | In a solve family | In a probe family |
|---|---|---|
| K1, K2, "the opener's answer lines up with the trials" | **a defect of the engine** | **a finding that the engine does not follow its own rule**, with no claim that the answer expected is ratified meaning |
| K6 to K9 | **a defect of the engine** | not judged: a probe decides nothing |
| "the trials leave no trace in the real design", "Always" | not judged: the solve's parts change the real design, and K8 judges it | **a defect of the engine** ("Always" in both kinds) |
| K3, K4 | **a defect of the engine** | the same |
| what cannot be supposed | a defect of the engine | a finding that the engine does not follow its own rule |
| a ring at the opener | **a change in what the engine does**: it is reported, and is not by itself a defect | |
| the bound of K1 | **a fault of the check's own bound**: the family, or the test bed it reads, changed | the same |

Why K3 and K4 are defects. Contract 6's bullet "What "depended" means" states when an answer worked out under a view depended on a substitution, so both directions of the flag are contract. It is Leo's ruling of 2026-12-16 on esc-11412-1, which picks "A: by what was read" and, for a child a body declared, "X: what it had been given". K3 and K4 hold the flag to that rule, read by the reference's trace in `sequences/dependence.rs`. K2 is the bullet after it: an answer that did not depend on a view's own substitution is an answer of the state the view was opened in. The ruled bullet ends by saying that under a view that breaks the requirement on kinds "the core gives flags by the same rule". So K3 and K4 are defects in a probe family too, where K1 and K2 are findings: what the contract disclaims for such a view is the meaning of its answers, not its flags.

The rule is not "the working-out reached a supposed place". It differs on two points, and the trace follows the ruled words on both:

1. A supposed place that its parent does not declare under the view answers "absent", "which depended exactly when finding it did, and a reader reaches no supposed place through it". The trace seeds only the supposed places that exist in the trial, so reaching such a place makes a read depend only where finding the place depended.
2. "Finding a child that a body declared (7.1) depended exactly when finding the body's own place depended, or an answer the body had already been given when it first declared the child depended." An answer to the request that declares the child is not yet given then. This is the trace's second clause: what the body was given afterwards does not count for finding the child, though the body's own answer depended.

## What it does

Code: `crates/reify-eval-core/tests/eval_core/trial_truth/`.

A **template** (`template.rs`) is a small design with holes, under one root scope `r`. A **family** (`families/`, one file each) is a template with: what each hole ranges over; its **slots**, the places a view may suppose, each with the outcomes a trial may suppose there; its **reads** (every member of `r` but the opener, the paths below members it names, and one path where nothing is declared); its **deciding lists**; and where it seats the opener: in `r`, or in an instance it declares, a scope that is a member of `r` (`template.rs`, `Scope`). A **filling** is one choice for every hole. A walk enumerates the fillings. For each, every non-empty set of one or two slots is put **on trial**, and the **domain** is every combination of their outcomes.

**As a probe family** every slot is a plain cell over an input of its own, and the opener is the probe `p`, whose unknowns are the slots on trial and whose constraints are the reads.

**Where the opener sits.** The opener is a member of `r`, or of the instance its template seats it in, which then holds it and the slots seated there. It names each place as the scope it sits in does (`Scope::names`): a place at or below that scope by its declarer, and any other place by a binding the instance passes down. The instance passes down a binding for every place outside it that the family reads or puts on trial, whatever a case's opener reads, so its declaration is the same for every opener of a filling.

**As a solve family** the opener is a solve `s`, each slot on trial is a solved part of it, and its constraints are the reads. The solve is the **reading solve** (`openers.rs`), a kind of the check's own registered under the toy solve's id, with its parts under the solved kinds' ids. It reads every constraint of every candidate through that candidate's view, whatever each gives, and logs each read as the probe does. It decides as the toy solve does: on the first candidate whose deciding constraints all hold (absent, or an int of zero or more). Its parts take their part of its decision, so its views keep the requirement on kinds. The reference interpreter is given the same design with the opener declared a probe, which gives it a trial, with what each node reached, for every candidate and every read. The toy solve itself (`toy::Solve`) is walked too, with a deciding list as its only constraints.

A **case** is a design (a filling, the slots on trial, a problem, an order of reads), an opener, a way of holding views, and a route. Each case runs on a core of its own, on an empty store, in the debug mode.

| Varied | Over |
|---|---|
| the problem (`problem.rs`) | each substitution alone; the whole domain in order, reversed, and with each candidate twice in a row |
| the order of reads (`reading.rs`) | in order; reversed; each read twice in a row. The first read of a place in a view waits; a read of a place an earlier read's work answered is replied to at once, by other lines of the core |
| the views (`reading.rs`) | one at a time; or every candidate's view opened first and the reads made constraint by constraint across them |
| the route (`route.rs`) | cold; the rest of the design asked first; asked after; asked in one request with the opener; the opener asked again across an edit of one int input, with the earlier request left live (the edited snapshot inherits) or ended (only the store is left), and then back |

The judge (`judge.rs`, `solve_judge.rs`) reads every log the host is told. An **oracle core** is a fresh core on an empty store, with the constant kinds and the same kinds under the toy ids as the core under test, asked as a host asks (`oracle.rs`). The **edited snapshot** of a trial is the snapshot with each supposed place holding its supposed outcome as a constant (`sequences/edited_snapshot.rs`). At the reads compared, an oracle core answers it without opening a view.

- **K1, the edited snapshot.** Each read of a trial that its edited snapshot speaks for (`sequences/single_view_reads.rs` decides which) gave what an oracle core answers at that path on the edited snapshot.
- **The bound of K1.** Each family states, for each trial, whether its edited snapshot is built and which reads it leaves out. The walk fails on anything else: a read silently left out is a read not checked.
- **K2, not depended, so the surrounding state's.** Every read of a node flagged "did not depend" gave what an oracle core answers at that path on the snapshot itself, whether or not K1 judged the read.
- **K3, the flag misses no dependence.** Where the reference's trace of the trial (`sequences/dependence.rs`) finds that working out the read depended on the trial's substitution, by contract 6's rule "What "depended" means", the flag says "depended".
- **K4, the flag is not over-cautious.** Where the trace finds that working out the read did not depend on it, the flag says "did not depend".
- **K6, the decision is the one the meaning gives.** A solve decides on the first candidate whose deciding constraints all hold on that candidate's edited snapshot, or that no candidate holds.
- **K7, a decided solve's constraints hold in the real design.** Each deciding constraint, asked by the host with no view after the solve, holds.
- **K8, the real design is the accepted trial's design.** After the solve decides, the host's answer at each read equals an oracle core's on the edited snapshot of the decided candidate.
- **K9, the real design is what the accepted trial saw.** Each read of the log's row for the decided candidate gave what the host is told at that path with no view.
- **The trials leave no trace in the real design.** In a probe family, wherever a route asks the rest of the design, the host's answers equal an oracle core's on the same snapshot.
- **The opener's answer lines up with the trials.** The opener's answer is of its kind's shape, and its log has a row for each trial the reference ran and a read for each constraint.
- **Always.** The debug mode never disagrees; every answer told is final; a panic of the core fails the walk and prints the case.

There is no K5. K1 to K4 judge each read against something that does not depend on the route, so "the flag and the outcome are the same on every route" needs no check of its own: on each route one of them holds or fails.

Each walk counts what it reached (`reached.rs`), and its gate test fails where a count it must reach is zero, so a walk that passes without reaching what it is for shows.

## Families and walks

Each template family is walked as a probe family and as a solve family, each one gate test (`gate.rs`). `a`, `b`, `n` are int slots and `f` a flag slot; `i` is a cell over an input that no view supposes. A slot written with a path (`g/x`, `list/[0]`, `m/<1>`) is a place below a member, and goes on trial as a probe family only.

| Family | Template | Holes | Slots, and what a trial may suppose there | Deciding lists | What it is for |
|---|---|---|---|---|---|
| cells over the unknowns | `x = cell[Tx]`, `y = cell[Ty]` | Tx, Ty: each list of one or two of a, b, i and the other cell, the order counting | a, b: the plain cell's own int, another int, a negative int; as a probe family also a flag | x and y; x and b | dependence through values at one and two removes; a read that never depended; two nodes declared alike, the second found in the store within one trial; a ring between x and y under the view, entered before or after a slot is read; a supposed value of another type; a read that depended and gives the surrounding state's answer; three trials or more in one run |
| a guard on trial | `g = guard(C, members)`, `y = cell[g/x, Ty]` | C: f, true, false; members: `x` over a constant, over a, over i, or `x` and `w` reading each other; Ty: nothing, a | f: true, false, and as a probe family an int; a: two ints; g/x: an int | y; a | a guard the trial opens and closes; a node that exists only under the trial and reads nothing supposed; a ring that exists only under the trial; a supposed place below a parent the trial makes absent, and below one absent in every trial |
| a count on trial | `list = collection(N, elem)`, `z = picker(K, list)` | N: n, a constant, i; K: a, a constant; elem: a cell over a constant, a cell over a passed down | n: 0 to 3, the plain n holding 1; a: two ints; list/[0]: two ints | z; n | a count larger and smaller than the surrounding one; an element that exists only under the trial; a read whose way to a supposed place a value decides; a place on trial that no edited snapshot can hold |
| a failure by value | `d = divided(cell[i], D)`, `e = cell[d]` | D: a, b, i | a, b: 0, a positive int, a negative int | e; d | an operation that has no value because of the trial, and what is blocked behind it |
| a call declaring a child | `m = call([Tm], sites)`, `k = cell[m's first child]` | Tm: a, i, both in either order; sites: one declaring always; one declaring only while f, bound at the call's "when", holds; one child per term; three sites, the middle one's callee reading the slot through a passed binding; two sites, one declaring <1> in the request that reads a, bound at the call's "beside", then <2> | a: 0, 1, 2; f: true, false, and as a probe family an int; m/<1>: two ints | k; m | a child a body declares under the trial, declared before and after its run first depended; a child declared in the same request as a read that depended; a child that exists only under the trial; a place on trial that no edited snapshot can hold |
| an instance given an argument | `inst = scope({w = cell[passed k]})` with the binding k | k: a, i, a constant; inst: a member of `r`, or a member of a guard on f | a: two ints; f: true, false, and as a probe family an int | inst/w and g/inst/w | a passed binding read through its declarer, the declarer's declaration depending or not |
| an opener inside an instance | `inst = scope({w = cell[Tw], u, the opener})`, passing down a and i; the opener's reads, in order: a, i, inst, inst/u, inst/none, inst/w | Tw: [a], [u], [i], [a, u] | a, a member of `r`: 7, -40; u, a member of inst: 8, -50 | a and inst/w; inst/u | a read through a view that names a passed binding, first in its view (the reads in order) and after the view has worked the declarer out (reversed); an unknown reached through a passed binding (a) and one that is a member of the instance (u); in a solve family, a part of a solve declared inside an instance |
| a shape under the trial | `sh = shape(Ts)`, `ms = measure(sh)` | Ts: a, i | a: two positive ints and a negative one | ms | a read through a view that waits on a section of the kernel |

Four families are a few designs each, with no holes worth a template or no log to judge:

| Family | Designs | What is judged |
|---|---|---|
| an opener met under the trial that took in nothing of it (`families/opener_met.rs`; a probe family) | `q`, a probe over a plain cell of its own whose trial reads a cell over p's slot; p reads q | p's read of q is flagged "did not depend" and gives the log q has in the snapshot: K2 (the last bullet of contract 6). K1 leaves the read of q out, and the family's bound says so. The reference follows the core's own rule for a view-opener met under a trial, so K3 and K4 witness nothing on that read |
| what cannot be supposed (`fixed/unsupposable.rs`) | an unknown bound to an input; to a constant; two unknowns naming one place; as the probe and as the toy solve | the opener answers the failure "not supposable" at the unknown that names no place of its own (contract 6, second bullet), and every answer told equals the reference's, on four routes |
| a ring at the opener (`fixed/ring.rs`; the toy solve) | a constraint reads `s` itself; a constraint reads a part the problem does not suppose | the solve answers "cycle" (contract 7.7), every part is blocked, nothing is decided, and every answer told equals the reference's, on four routes |
| an unassigned unknown (`fixed/unassigned.rs`) | a cell over the slot; a guard on it; a collection counted by it; an opener of the check's own (`openers.rs::SupposingAny`) that supposes absent, a failure, and an int as a control | K1 on every read, against an edited snapshot made by hand with `constant::constant_absent` and `constant_failure`, and K2. No reference, so no K3 or K4. Contract 8: "A solver that assigns unknowns one at a time gives the unassigned ones an outcome that says so" |

**What the gate plays** (`extents.rs`; the extents are data), per template family and kind of family:

1. every filling, each single slot on trial, each substitution alone, every read in order, cold;
2. every filling, every set of slots on trial: the whole domain in order with the reads in order, reversed and twice; the whole domain reversed, and with each candidate twice, with the reads in order; cold;
3. the cells family, over its fillings whose two cells have one term each, and the family of an opener met under the trial: the whole domain in order, on every route but cold; across an edit, the input "i0" one up and one down with the earlier request live, and the own input of the first slot on trial, which that opener's trials do not read because the slot is supposed, one up, live and ended. The shape family also on the route "the rest asked first";
4. the same two families, over the same fillings: views held together, the whole domain in order, cold;
5. solve families: the toy solve itself on each deciding list, the whole domain in order, cold.

In a solve family lines 1 and 2 are played with the family's first deciding list, and its other lists on the whole domain in order with the reads in order. A deciding list changes the decision and nothing a trial reads.

**What the gate narrows, and the wider walks keep.**

- In the cells family: thirteen of the sixteen term lists (a pair of a, b and i in one order only: neither can ring, so the order changes only which is read first); one of each two fillings that differ by swapping the slots a and b, 97 of 256, which drops the difference between a's and b's outcomes in the swapped half; a pair's substitutions alone; the routes and held views on the fillings with more than one term in a cell.
- In the failure family: D = b, the swap of D = a.
- Everywhere: the cross product of the problems with the orders of reads; every int input edited; the ended request on an edit of "i0"; the routes and held views on the guard, count, failure, call, instance and opener-inside-an-instance families.

A wider walk plays its family's whole extent where that is at most `WIDER_CASES_AT_MOST` cases (6,500, in `extents.rs`): every filling, every set on trial, every problem read every way, views held together on every problem, and every route over every int input, one up and one down, live and ended, with every deciding list under the reading solve and the toy solve in a solve family. Otherwise it plays the narrowed extent (`probe_wider` and `solve_wider`). `walk::cases` counts a walk's cases without playing it, and a unit test of `extents.rs` holds every wider walk to the budget, so a family that grows is narrowed rather than nearing the offline lane's ceiling. Which walks are narrowed follows from the families and the budget, and nothing pins it. On 2026-12-10, with the budget at 6,500, the cells, guard, count and call families were narrowed as both kinds of family, and the failure, instance and opener-inside-an-instance families as solve families; the cases each walk played that day are under "Run it". The three families under `fixed/` have no wider walk: the gate plays each whole.

What a narrowed wider walk no longer keeps:

- Over the fillings the family does not name its smallest: anything but the problem in order, read in order, cold. No candidate alone, no other problem or reading, no routes and no held views there. Only the cells family has such fillings (240 of its 256); the others name every filling their smallest. So the narrowed cells walk does not contain the cells gate walk: on the gate's 87 fillings that are not the smallest, the gate plays each candidate alone and the whole domain, and the wider walk only the problem in order.
- Over its smallest fillings: the routes and the held views with any problem or reading but the problem in order read in order.
- In a solve family: every deciding list but the first, except on the problem in order, read in order, cold; and the toy solve on anything else. A deciding list changes the decision and nothing a trial reads.

What a narrowed wider walk still keeps beyond the gate: every filling, so in the cells family all sixteen term lists and both halves of each swap, on the problem in order; and over its smallest fillings, the cross product of problems with readings, cold, and every route over every int input, one up and one down, live and ended.

## Coverage record

The files the check describes, source and test bed, each with its blob id and what of it the check reads, are in `coverage.toml` beside this file, the one home of that list. `tests/infra/test_skill_coverage_records.sh`, a merge-gate member, fails while any listed file's `git hash-object` differs from its recorded blob, naming the file, how to read its change, and this skill. The last re-confirmation is the last commit that changed the record, `git log -1 --format='%h %ad %s' --date=short -- .claude/skills/eval-core-trial-truth/coverage.toml`, whose message carries the evidence; that commit is the sync commit `/maintain-formal-verification-skill` asks for. Confirmations made before the record took this form are in this file's history (`git log -p -- .claude/skills/eval-core-trial-truth/SKILL.md`).

### Re-confirming the record

For a task that edits a listed file:

1. Commit your code change first, so that a scratch variant can be dropped with `git checkout -- <file>`.
2. Run the gate, `bash tests/infra/test_skill_coverage_records.sh`, to list the drifted files and the command that shows each one's diff.
3. Run the check (the command under "Run it") and see every walk pass with each count it requires above zero; a walk fails itself on a zero count.
4. Read each file's diff against its `what`. Re-point the entry where covered code moved, was renamed or was split, and add an entry for a new file the covered code now lives in. A test-bed entry is re-confirmed the same way, by reading what changed in what the check reads of it; "When a change is intended" says what a change to the edited snapshot, `single_view_reads.rs`, `sequences/dependence.rs` or a toy kind asks for.
5. For each rule that changed, re-apply its variant from "Shown to fail" as a scratch change, run the check, see it fail as the row says, and drop the change. For a new rule, do as "When a change is intended" says: a hole, a family or a route, and a row.
6. Update the `what` of anything that changed. An edit that touches nothing a `what` names still needs step 3 and the reading stated.
7. Set each blob to the id the gate reports, in the same change.
8. Put the evidence in that commit's message: the check's `test result` line and per-walk lines, each variant applied and what caught it, and what the reading found.

Updating the ids without doing this defeats the gate. A reviewer should ask for that evidence in the commit message and treat its absence as a reason to request changes. Two tasks that edit the same listed file conflict on its blob, and the later one re-confirms on the merged tree. A change to the record alone lands through the merge queue on a task branch, since the gate runs in the merge tier.

**What the gate does not do.** It shows drift, not that the confirmation was done. It does not run the check or re-apply the variants, which would cost a rebuild and about 150 CPU-seconds of check on every merge that touches the core; every task on these files grows by this step, and that is the intended cost. At task tier the gate is selected only when the record or the gate itself changes; selecting it for an edit to a listed file is #11079.

## Shown to fail

**In the tree.** Ten tests of `shown_to_fail.rs` run a walk on a core with a wrong kind in a right kind's place, and assert the check and the grade it fails:

| Wrong kind, in the core under test only | Fails |
|---|---|
| a cell that answers one more than its sum | K1 |
| a probe that flags every read "did not depend" | K2 where the answer differs from the surrounding state's, K3 where it does not |
| a probe that flags every read "depended" | K4 |
| a reading solve that decides on its first candidate whatever its deciding constraints give | K6, and K7 where the real design violates one |
| a solved part that answers one more than its part | K8, K9 |
| views held together but each candidate read through the next candidate's view | K1 |
| a probe that opens no view | what cannot be supposed |
| a solve that tries nothing | a ring at the opener |
| a probe that adds one to every int of a log it read | K2, in the family of an opener met under the trial |
| an opener that supposes absent where its plan says a failure | K1, in the family of an unassigned unknown |

No scratch variant below is caught by K4 or by K8 alone, so the wrong kinds are what shows those two able to fail.

**As scratch changes to the crate.** Each of 28 variants was applied to `crates/reify-eval-core/src` on 2026-12-09, at main `0a8783542a` with the test code of this skill's own commit, the gate run, and the change dropped: 27 in one uniform pass, each built into a test binary of its own, and the `Lookup::new` row by a reader who followed this skill cold. The gate catches 24. The `read_through_view` row, not caught then, was applied again at main `b2720bda85` with the test code of task 11592, whose family catches it. "Walks" counts the eighteen walks of `0a8783542a`, which the other rows were measured on: the two walks of an opener inside an instance were not run against them; where a variant changes a level, some of the ten wrong-kind tests fail too, because each asserts the exact checks its wrong kind fails. "Fails" gives what a walk reports: in a solve family K1 and K2 are graded a defect, in a probe family a finding that the engine does not follow its own rule; K3 is graded a defect wherever it appears, and appears beside K2 in every row that has K2 (for what a K3 beside a K2 means, see "Reading a failure").

**How a view is opened, and what it holds**

| Broken variant | Caught by |
|---|---|
| `Indexes::open_view` keeps only the first of two supposed places | twelve walks. K1 in the cells family as a probe family: the read of the cell over the forgotten place gives the surrounding state's answer. As a solve family the forgotten part reads its own solve under the view, so the solve answers "cycle" and tells no log: "the opener's answer lines up with the trials" |
| `serve::view_read::open` accepts a substitution that names one place twice | "what cannot be supposed": the opener tells a log where it must answer "not supposable" |
| `serve::view_read::open` turns a supposed failure into absent | K1 in the family of an unassigned unknown, and nowhere else: no other opener supposes a failure |
| `View::read` asks for view 0 whatever the view's ordinal (from the third trial on, an earlier trial's view answers); and its form that never closes a view | sixteen walks each. K1 everywhere; in the solve families also K6: the solve decides on a candidate whose constraints held only in another candidate's view |
| `serve::view_read::open` gives every supposed outcome one content, so a reader of a supposed place finds an earlier trial's result in the store | sixteen walks. K1; in the solve families K6 and K9: the solve accepts a candidate on a stale constraint that the real design violates |
| `Executor::work_out` honours a supposed outcome at a path the view does not declare | the guard family with g/x on trial, and the call family with the call's child on trial, both as probe families: K1 and K2. With the guard closed by the trial, the cell over g/x gives the supposed 50 where the edited snapshot gives 0 |
| `serve::view_read::serve` settles a read in the opener's own index where the place is answered there | fifteen walks: the core panics "at rest with no ring of waits left, live requests still want" |
| `Executor::read_through_view` resolves a read against the view's index, not the opener's | the family of an opener inside an instance, both kinds, and no other walk: the core panics at `src/resolve.rs:63`, "a declarer's answer or its run's first child filed its declaration", in each walk's first case (Tw = [a], a on trial alone, one candidate, the reads in order, cold), whose first read through the view, c0 = r/a, names a passed binding. The panic stops the walk and prints the case; no check is graded |

**The level of an answer, and the flag**

| Broken variant | Caught by |
|---|---|
| `Indexes::open_view` gives a supposed place the level of the enclosing state | sixteen walks (every walk that tells a log), K2: a read of the place, or of anything over it, is flagged "did not depend" and gives what the snapshot does not |
| `Task::answer_read` does not raise a body's level by what it read | nineteen walks at #10572 (sixteen when the row was written), K2 |
| `Reading::reply` takes a read that waited at level 0 | sixteen walks, K2 |
| `Answers::into_viewed` tells the body "did not depend" whatever the level | sixteen walks, K2 |
| `Lookup::found` gives a result found in the store level 0 | nineteen walks at #10572 (sixteen when the row was written; eighteen at #10573's tree merged with #10576), K2: a second node declared like one the trial already worked out, and a repeated candidate |
| `Lookup::new` starts a lookup at level 0 whatever the level of its node's declaration | nine walks (the guard, count, call and instance families as both kinds, and an unassigned unknown), K2: an element that exists only under the trial's count, found in the store, is flagged "did not depend" and gives -6 where the snapshot answers absent. The cells, failure and shape families pass |
| `serve::read::settle` takes a place already answered in the view at level 0 | sixteen walks, K2: the reads made in reverse and twice |
| `Executor::read_through_view` stamps a read replied to at once with the opener's level | sixteen walks, K2 |
| `resolve::declared_below` drops the level of a declaration | nine walks, K2: a node that exists only under the trial and reads nothing supposed, in the guard, count, call and instance families and under an unassigned unknown. The cells family passes |
| `Task::start` starts a body below its declaration's level | the same nine walks, K2 |
| `Executor::declare` gives a child a run declares level 0 | the call family, both kinds, K2: the read of a child declared from a term on trial |
| `Executor::break_rings` gives a ring's nodes level 0 | the cells and guard families, both kinds, K2 and K3: a ring that exists only under the trial |

**Another opener, and the opener's own answer found again**

| Broken variant | Caught by |
|---|---|
| `serve::view_read::opens` never defers, so an opener that took in nothing of the trial opens its view inside it | the family of an opener met under the trial, K2, and no other walk: the read of that opener is flagged "did not depend" and gives a log the snapshot does not have |
| `Executor::step_check` does not compare a record member's content | three walks (the cells family as both kinds, and the family of an opener met under the trial), K1, on the route across an edit of "i0" with the earlier request live: on the edited snapshot the opener tells the log it told before the edit, a read of `i` giving 1000 where the edit made it 1001 |
| `Entry::outside` gives an inherited opener nothing its views read outside them | the same three walks, K1, by the same case: the inherited log is confirmed across the edit |

**Not caught**, four:

- **`Executor::step_check` does not check a record member's flag.** Applied at main `b2720bda85` with the test code of task 11592, every walk passed, the two of an opener inside an instance included. To catch it, a walk needs the opener found in the store across two snapshots that differ only in whether a read reaches the place on trial, with the same content. No template has such a pair. The store-validity check has the family (`an_opaque_view_opener_telling_whether_its_read_depended`) and the row.
- **Three that need a view inside a view**: `Indexes::open_view` letting the outer outcome win at a place both views name; `Answers::depended` taking the flag from the deepest level read; `serve::view_read::opens` deferring always. See "Not covered".

What the 24 caught do not show: the wider walks were not run against the variants, and a variant that changes only how often a body runs or the store is probed, with every answer and flag as before, passes this check.

To apply a variant again: make the edit, run the command under "Run it", read the printed case against the row, and `git checkout -- crates/reify-eval-core/src`.

## Reading a failure

A failure prints, for the first case that failed each check: the check, in words; what a failure of it is (the table under "Which views have a meaning"); the family, the kind of family and the filling; the design, member by member; which slots are on trial and what each trial supposed; the opener and the order of its reads, and in a solve family what decides; the route as numbered host calls, and which call and snapshot the log was judged on; then the read, what it gave and its flag, and what the oracle gives, naming the oracle. Cases are walked in a fixed order, so the same fault prints the same case.

To replay a case by hand, write the printed design with `sequences::under_r::r` as the tests of `template.rs` do, build a core as `openers.rs::Opener::core` does, and make the printed host calls.

Real fault or fault in the check:

- **Suspect the core** on K1 where the read gave the surrounding state's answer, or another trial's, and the edited snapshot's answer is what you expect from the design: the view did not hold what was supposed. On K2 where a read flagged "did not depend" gave something the surrounding state does not answer. On K6 to K9: a solve decided on what the real design does not show. On "the trials leave no trace in the real design": a trial left one. On "the opener's answer lines up with the trials" in a solve family: the solve answered a failure, most often "cycle", where its trials should have run.
- **Suspect the check** when the oracle's answer looks wrong too. An edited snapshot leaves a supposed place as it is where no read of the trial worked out its parent (`sequences/edited_snapshot.rs`), and a node left there may read the opener. So `oracle.rs` shares the answers on such an edit only between cases of one design. Shared across deciding lists, they once failed K6 in the wider solve walk of an opener inside an instance (task 11592). Other causes: a family's template, a toy kind (`tests/eval_core/toy.rs`), the edited snapshot or the reference changed. On "the bound of K1": the family states which reads of a trial the edited snapshot leaves out, and that changed. Find which read and why before touching the bound. On "the walk left these counts at zero": a walk no longer reaches what it is for. Find out why before touching a required count.
- **K3 or K4 alone** means the flag and the reference's trace disagree while every outcome is right. Work the read out by hand from the four clauses at the head of `sequences/dependence.rs` and contract 6's "What "depended" means". If the trace agrees with the contract, the engine gives a flag the contract does not: a defect, whichever way the flag is wrong, reported as under "A finding stays a finding" below. If the trace disagrees with the contract, that is a fault of the check's oracle: report it, and do not change the trace or the engine in the same breath.
- **K3 or K4 beside K1 or K2 in the same case** may follow from the answer that failed K1 or K2. The trace is the reference's working-out, so it assumes the engine worked out each answer as the reference did. Once an answer differs, a later read of the trial can carry a flag that follows the contract's rule over what the engine actually read and still disagree with the trace. (A read failing several checks is reported under the first, so this concerns the trial's other reads.) In a probe family, where K1 and K2 are findings that the engine does not follow its own rule, do not take such a K3 or K4 for a separate breach of the contract: settle the K1 or K2 finding first, then judge the flag again.
- **A wrong-kind test fails** (`a_cell_one_more_than_its_sum_fails_…`, `a_probe_flagging_every_read_…`, and the like). Each asserts the exact set of checks its wrong kind fails, so it fails when your change adds a failure to that set or takes one away. It is not a broken test: read the walks' failures, which have the same cause, and leave the assertion alone.
- **Many walks fail at once** where the change is to something every view read passes through. The first walk in the printed output is not special. Read a solve family's failure first: there a wrong outcome is a defect with no qualification.
- **The oracle is not view-free everywhere.** An oracle core opens no view at the reads K1 compares. On the snapshot itself it opens views wherever a path is, or reaches, a view-opener: in a solve family a read that reaches a solved part runs the solve. A read flagged "did not depend" reaches none on a correct core, so K2's oracle is view-free exactly where K2 passes.

**A finding stays a finding.** A failure under your own change is a fault in that change. If the code on main breaks a check, do not weaken a family, a check, a bound or a count, and do not fix the core in the same breath. Report the printed case and what kind of failure it is, search the task store for it (`search_tasks`, and `get_task` on ids you were given), and bring it to Leo. Only Leo changes `docs/evaluation-core-contract.md`.

## When a change is intended

- **How a view is opened, or how a read through it is answered**: the answers must still agree. Add a hole, a family or a route in which the new rule decides something, and show that removing the rule from the source makes the walk fail. Add the row to "Shown to fail".
- **How the level of an answer is worked out, or how it becomes the flag**: if a flag changes, K3 or K4 fails, and the engine departs from contract 6's "What "depended" means". Only Leo changes that text, so bring it to him before touching `sequences/dependence.rs`. If no flag changes, show that the variant for the line you changed still fails, and where "Shown to fail" has no row for that line, add one: break the line, run the gate, record the walks and the check.
- **A new way for a body to read through a view** (a read of several refs at once; a read before the view that the view must hold fixed): add a walk of reads beside the two in `reading.rs`, or an opener in `openers.rs`. A way of reading that no opener of the check uses is not covered.
- **A new toy kind, or a change to one**: give it a template if a view can change what it answers. The reference interpreter must know the kind first (`sequences/reference.rs`).
- **The edited snapshot or `single_view_reads.rs`**: a family's bound on K1 may move. A read newly left out needs a reason you can state. A place newly holdable belongs on trial in a solve family.
- **A change after which a view's answer differs from the edited snapshot's on purpose**: that is a change to what a view means (contract 6). Bring it to Leo before touching a family or an oracle.
- **A row of "Shown to fail" whose function you changed**: apply the variant again and see it fail. Where the rule it breaks is gone, take the row out and say so in the commit message. The store-validity skill has rows for `step_check` too: bring both tables into line.
- **Cost**: a family's cases are its fillings, times the sets on trial, times what the gate plays. Prefer narrowing a hole in the gate, and keeping it in the wider walk, over dropping a line. Never drop what a family is for. Keep the gate near its present time. A wider walk past `WIDER_CASES_AT_MOST` cases is played narrowed, and each wider test must stay under DA6's 3x floor of the heavy tier's per-test ceiling, 720 s of 2,160 s (`docs/prds/offline-deep-test-lane.md`): where one comes near it, lower the budget or narrow further, and never raise the ceiling.
- **A new family** supplies its template, the gate's list for each hole, what a swap of two slots is (or none), its smallest fillings, each slot's type and seat, its deciding lists and its bound on K1. It gets a gate test for each kind with the counts it must reach, and a wider walk.

## Not covered

- **What was there last time** (#10572; contract 5.7). No family's kind uses `previous`. Leo ruled on 2026-12-13 (esc-10572-4, question Q-C13 (b), "No for now") that a run under a view is handed nothing from last time: it gets no outcome and no state, "what changed" answers nothing, and it runs cold and keeps its own claim (`Indexes::previous`). So a warm node under a trial computes what a cold run computes, but it can still find in the store a warm result a run outside the view filed at the same key, which the reference's cold trial would not match, and a family with one needs a judge that allows the kind's tolerance. Since Leo's ruling of esc-10573-3 (2026-12-14), the warm node keeps its own claim there, but a view-opener whose trials took the result of a run that asked for last time, given something or not, is not deterministic (`asked_last_time`, which `finish::filed` files, `Lookup::found` copies and `recorder::answered` reads); no family's kind asks, so no walk here sees it. Warm starts under a view are left to the geometry and compute kinds' design (task #10611). A run that returns the result it was handed and calls no `keep` carries forward the state it was handed (`finish::content_and_state`, the same ruling). These rules are checked by `previous::previous_is_last_final_answer_outside_views_and_changed_covers_only_reads_made`, `previous_questions::q_c13b_a_node_under_a_view_is_handed_nothing_and_keeps_its_claim_but_its_solve_does_not` and `previous_questions::q_c13c_after_a_commit_the_inner_warm_result_is_found_as_its_trial_saw_it` (the run under a view), `previous::a_result_returned_again_by_a_run_that_kept_nothing_carries_the_state_it_was_handed` (the state carried), `previous_questions::q_c12_a_result_returned_again_is_compared_with_the_returning_run`, `warm_answers_stay_within_tolerance_of_cold_along_a_chain_of_small_edits` and `state_kept_by_a_run_that_answers_a_failure_reaches_the_next_run_through_previous` (the rest of the ruling); the rest of the leaf by `tests/eval_core/previous.rs`, `tests/eval_core/previous_questions.rs` and the random sequences' G0 with its `warm` and `warm_solve` features (`sequences/warm_draws.rs`, `warm_solve_draws.rs`, `warm_told.rs`), whose check 2 and order check are handed the session's warm results. Reaching these rules from a walk is task #11771.
- **Views inside views**, beyond what three tests at three levels of view show (`a_solve_deferred_from_inside_two_views_answers_in_the_enclosing_view_s_state`, `a_solve_follows_only_a_view_whose_own_substitution_it_took_in` and `a_view_opened_inside_two_views_supposes_both_outer_substitutions`, in `tests/eval_core/nested_views.rs`). One family here has a view-opener that another's trial reads, and it defers; none has one that follows a trial. The edited-snapshot comparison at three levels is task #11251. For a view inside a view the plain edited snapshot is not the meaning: an answer the opener took in before its view stays as taken in (contract 6; Part C, "One rule for every view"). A suspected wrong "did not depend" at an outer-supposed place that exists only under the inner trial is task #10924.
- **The oracle for views that shares no rule with the core** is the edited snapshot of task #11059, walked here at one level of view. The skill `eval-core-snapshot-function` still says, under "Not covered", that this oracle "waits on task #10893". That sentence is stale, and task #11251 carries the note to correct it.
- **The solver on a real solve kind**: the instance layer's test solver (tasks #10655, #10656) and the solve design (#10610). The reading solve and the toy solve try candidates from a list. That the value returned was tried whole (catalogue S2) holds of them by construction and says nothing of a real solver. That the real design is what the accepted trial saw (S3) is checked here for deterministic toy kinds, and no walk here trims. Trimming is built since #10573. The sequences G0 trims at random points (`HostEvent::Trim`), and at the gate's seeds it found no case of the shape below. The case inherited from esc-10572-4 is an S3 counterexample under trimming. A warm solve's accepted trial computed w = 5, a result only trials reach; trimmed while the solve's snapshot is held, w at its own path is handed its last answer, 4, returns it again, and k = -1 breaks the constraint the stored solve answer says holds. Leo ruled on it on 2026-12-14 (esc-10573-3, R2, "Label now; keep trial after"). In #10573, a view-opener whose trials took the result of a run that asked for last time is not deterministic (contract 5.6), so a fresh evaluation handed the session's results that are not deterministic agrees with it. That the solve's answer keeps the results of the trial it accepted, so that S3 holds after a trim, is task #11995; until it lands a full store can show the solve's answer beside a constraint off by up to the tolerance of a node it read. `previous_questions::a_solve_s_answer_still_holds_after_the_trial_result_it_accepted_is_trimmed`, revised as ruled (k within w's tolerance, k >= -1, until #11995 restores k >= 0), and the tests of the ruling beside it in `previous_questions.rs` pin the label. An inner solve under an outer trial (S9) is a view inside a view.
- **A view that supposes absent or a failure**, beyond three fixed designs judged by K1 and K2. The reference interpreter and the toy solve cannot suppose them, so there is no flag reference and no solve there.
- **A value that is not an int, seen as itself.** Every opener here reads a constraint as an int, so a flag or a members value is seen only by its type, and a supposed flag is judged through the structure it controls. A supposed value of another type at a node whose kind declares children is read by nothing.
- **A body that reads a node before it opens its view**, and what it took in: the probe and the solves read only data first.
- **Places the edited snapshot cannot hold**: an element of a collection, a child a call declared, a member of a scope whose members are not an input, two sibling instances supposed apart. Two probe families suppose the first two and are judged by K2 to K4; K1 has no oracle there. A solve family puts only members of `r`, or of the instance its opener sits in, on trial.
- **A view-opener's answer found again, in general.** The route across an edit asks the opener again after one input changed. Where a stored opener applies across kind versions and on another core's store is the store-validity check's, and what a new snapshot inherits is the snapshot-function check's.
- **Limit settings and budgets under a view.**
- **Schedules.** One order of ready bodies and of delivered sections: the kernel is ungated and every ask is run to rest.
- **Two parts of "What "depended" means" that no walk reaches.** The rounds of the expression evaluator's adapter (contract 2.5): every read a body made counts, whichever round made it, but no toy kind evaluates an expression, so no body here reads in rounds (the adapter's own test, `crates/reify-eval-instances/src/adapter/round_reads.rs`, checks that no round reads a place the full pass does not). And the flag of another view-opener met under the trial: the reference defers it by the core's own rule, so K3 and K4 witness nothing on that read, and K2 judges it (`families/opener_met.rs`).
- Designs outside the templates, more than two slots on trial, the instance layer. Results that are not deterministic: every template's kinds claim determinism, so no trial reads one, and no walk demotes a view-opener for one (contract 5.6); `determinism.rs` checks the demotion.
