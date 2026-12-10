---
name: eval-core-snapshot-function
description: "Check a change to how the new evaluation core (crates/reify-eval-core) serves requests and carries answers across edits against its first promise: an answer is a function of the snapshot and of nothing else. Use when a change touches src/host.rs, requests.rs, budget.rs, demand.rs, kept.rs, confirm.rs, confirming.rs, snapshot.rs, limit_check.rs, waits.rs, in_progress.rs, the keepers, inherit, unkeep, file, prune or not_live of index.rs, or evaluate, inheriting, end, replace_demand, release, prune, awaited_work, demand, turn, wait, run, walk_on, recheck, answer_again, walk_ended, drop_unwanted_work, drop_work_not_awaited, drop_work_if_unwanted, break_rings, the Ask::Read arm of advance, charge_resolution or tell of executor.rs, or tests/eval_core/snapshot_function/; when that test fails; or when asked whether the core can show a stale answer after an edit, or one that depends on the order of requests. NOT for: a core built on another core's store (use eval-core-store-validity), the order ready bodies run in, results that are not deterministic, trimming, the old engine (crates/reify-eval), or the instance layer."
---

# Answers are a function of the snapshot (the evaluation core)

**The property.** For every sequence of host events, every snapshot it makes and every path, each final answer equals the reference meaning of that snapshot and path. Within a snapshot, an answered path keeps its answer. (Contract 11, G0; contract 4.4.)

**The harm when it breaks.** After an edit the engine shows an answer that belongs to an earlier state of the design, or one that depends on the order of requests, and nothing reports it. Every GUI action is an edit.

The check is a bounded exhaustive walk of the real crate through its host interface (`src/host.rs`), judged by the reference interpreter of `tests/eval_core/sequences/`, which shares no code with the core. It is not a model and not a proof: a pass covers the designs, moves and bounds below and nothing else. It can be exhaustive because `Executor::turn` runs every ready body on the calling thread and a finished section is delivered only by `wait` or `drain`: what the core does is a function of the order of the host's calls, so enumerating the calls enumerates the behaviours. No verifier that runs on Rust is installed on this host, and a hand model of built code would only show that the model is right.

It complements two checks that are already there. The random-sequence test (`sequences::g0`) checks the same property on random designs and random sequences; its host never ends a request at a later point, never drops a snapshot value, and takes a turn only inside an event that opens a request or replaces a demand. The store-validity walk (skill `eval-core-store-validity`) enumerates sessions of one-path requests, each run to rest, and is the check for a core built on another core's store.

**The two skills share files.** `kept.rs`, `confirm.rs`, `confirming.rs`, `index.rs`, `requests.rs`, `snapshot.rs` and the inheriting and confirming paths of `executor.rs` are in both coverage records. For a change to one of them, follow both skills and run both checks: each has families the other lacks.

**A third skill judges the same walks.** `eval-core-no-extra-work` adds rules R0 to R7 about which bodies ran (`snapshot_function/runs.rs`), judged in the sessions of these walks (in a few walks, all but the longest), and six families with eight walks of its own, which P0 to P6 judge too. A failure that names a rule R0 to R7 is that skill's to read. A change to `executor.rs`, `kept.rs`, `confirm.rs`, `counters.rs` or `host.rs` is in its coverage record as well as this one's.

## Run it

```
cargo test -p reify-eval-core --test eval_core snapshot_function -- --nocapture
```

Twenty-six walks, 55,928 sessions, 230,814 moves and 618,459 answers compared: eighteen walks are this skill's, and eight belong to `eval-core-no-extra-work`, whose run checks are judged in the same sessions. After the build, in the dev profile, a passing run took about 190 s and 360 CPU-seconds on 32 cores at a load average of 120 to 146 (2026-12-10). The eighteen walks alone, before the run checks, took about 25 s at a load average near 20, and about 220 s at a load average near 160, 230 CPU-seconds with their 48-second build (2026-12-09). The run checks cost a walk 1.07 to 1.9 times its CPU, and `eval-core-no-extra-work` says how that is kept from making a walk the slowest of its tier. A run that fails stops its walk at the first mismatch. Within the whole `eval_core` binary it runs beside the random-sequence test and the store-validity walk, which set that binary's wall time. `cargo` is the trampoline on PATH (see `CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line per walk with what it reached, and under it the most index entries touched and store lookups it measured. A line, and a gate test's "the walk left these counts at zero" failure, names the walk by its family and alphabet and, for a walk with a setup, by the setup in words (`GateWalk::label`), so two walks of one family and alphabet read apart.

The wider walks are the gate's walks one move longer, in `crates/reify-eval-core/tests/eval_core/snapshot_function_wider.rs`. Five go two moves longer: the chains of a cell past a depth setting, a measure over a shape and a picker leaving an arm over a shape, the picker beside a held shape after a held edit, and the two cells four snapshots deep. They are `#[ignore]`d, so the gate skips them. The offline deep-test lane runs them in release, after merges and at idle priority: they are the tenth atom of its heavy filterset (`scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`). Run them by hand for a change to the covered code that you want checked harder:

```
cargo test --release -p reify-eval-core --test eval_core snapshot_function_wider -- --ignored --nocapture
```

In release under nextest on 2026-12-10, all eighteen tests in one run at a load average of 166 to 184: 20 to 1,043 s each, 403 CPU-seconds and 17.5 minutes of wall time in all, the run getting about 0.4 core at that load. The five walks two moves longer took 20 to 170 s in that run, and 3 to 17 CPU-seconds each alone, cargo and nextest included. The longest walks are still one move longer. Their times measured against the heavy tier's per-test ceiling, and whether that margin is enough, are recorded in DA6 of `docs/prds/offline-deep-test-lane.md`, the normative copy of the ceiling argument. Measured by hand on 2026-12-08 and 2026-12-09, each test alone and one move longer, the walks took 0.2 to 46 CPU-seconds each, about 180 CPU-seconds and 472,000 sessions in all, the two-cells requests walk the longest (140,000 sessions, 46 CPU-seconds). Since then the run checks of `eval-core-no-extra-work` are judged in these walks too, and eight wider tests were added for its families: 26 tests. Measured each alone on 2026-12-10 at a load average of 160 to 285, the two-cells requests walk took 107 CPU-seconds against 100 without the run checks, and the 26 about 570 together.

## What it does

Code: `crates/reify-eval-core/tests/eval_core/snapshot_function/`.

A **family** (`families.rs`) is one small design written in the model the reference interpreter reads (`sequences/design.rs`), with its named edits (each a set of input changes), its demands (each a set of paths) and the paths compared whether demanded or not. A **session** is a sequence of a host's moves on one core, built on an empty store with every toy kind, the probe and the toy kernel, in the debug mode (`driver.rs`):

| Move | The host call |
|---|---|
| `Open` on a held snapshot, or on an edit of one | `Snapshot::edit` if on an edit, then `Core::evaluate` with one of the family's demands and a paths budget or none. The edit and the first request on the new snapshot are one move, since what a snapshot inherits is taken at its first request |
| `Turn`, `Wait`, `Run` | `Core::turn`; `Core::wait` (one section delivered, then a turn); `Core::run` (to rest) |
| `End` | `Core::end` |
| `Replace` | `Core::replace_demand` |
| `Forget` | the host drops its value of a snapshot, so that the core may drop that snapshot's index |

What a host is offered depends only on what a host can see (`Driver::offered`): no `Turn`, `Wait` or `Run` while the core is known idle, no `Turn` straight after one, a `Wait` only while a turn has said sections are running, no edit that changes nothing. An **alphabet** (`moves.rs`) narrows the rest: which demands, edits and budgets, which snapshots may be asked on and edited from, which requests may be ended, whether `Replace` and `Forget` are offered, the most requests live and snapshots made.

A **walk** (`sessions.rs`) is a family, an alphabet, a setup (a fixed first few moves) and a length N. It plays every session made of the setup and up to N offered moves, shortest first, each on a core of its own, and closes each with the probe. After every move the judge (`judge.rs`) checks what the core told:

- **P0, the same moves, the same events.** A session is replayed from its first move each time it is extended, and its moves show what they showed before (progress notes aside).
- **P1, right answers at every publication.** Each answer told equals the reference interpreter's for that snapshot's inputs and that path, a probe node's log of dependence flags included. An answered path keeping its answer (P2) follows, since the reference is a function of the inputs.
- **P3, told what is demanded, once.** An answer goes to a live request, at a path it demands, once per time the path enters its demand; and whenever a move leaves the core idle, every live request holds an answer at each path it demands.
- **P4, no request ended but by its own budget**, once, with no answer after. In a plain family, for a request whose demand was never replaced: a budget of at least what a fresh reference resolves for the demand never ends it; and the first request of a session with a budget below that is ended by the time the core is idle.
- **P5, the debug mode agrees.** No `Event::Disagreed`.
- A panic of the core fails the walk and prints the session.

**The closing probe** (P6) runs the core to rest, then on each snapshot the host still holds opens one request for every compared path, runs to rest and judges each answer; then it ends every request and drains.

**The work checks** (`work.rs`) judge a family that says it is plain (cells, scopes, guards, collections, shapes and measures; no call, no view-opener, no ring, no limit setting edited) and that its walks are judged:

- **P7, no box for a reader that left** (contract 4.4, "never brings a node up to date on behalf of a reader whose earlier reads have changed", as the core applies it, one read deep). At the rest that opens the probe, every box the toy kernel made has the side of a shape the reference works out for a demand some request of the session held, on its snapshot, during a turn, a wait or a run.
- **P8, work follows the change, for a finished parent** (contract 4.4's last paragraphs, 11 G1). For a request opened on a snapshot that inherits, with the core idle and every request answered before it, then run to rest: the paths resolved number at most those the new demand needs and the source did not keep on its way, plus those it reaches whose direct reads changed (`meaning.rs::Rework`).
- **Nothing read changed, nothing done.** On such a step, where nothing the demand reaches read anything that changed: no path resolved, no body run, no store lookup.
- The index entries touched and store lookups of such steps are measured and printed beside the bound, and asserted on nowhere.
- Which bodies ran, and whether any ran twice, is `runs.rs` and the skill `eval-core-no-extra-work`.

Whether a request's snapshot inherited is not something a host is told. The driver keeps its own account of which snapshots have an index and of what a new index inherits from (`Driver::open`, `Driver::prune`). **It is a model of `Executor::prune`, `Executor::inheriting` and `kept::inherits` inside the test: a change to any of them must be mirrored there**, or the work checks and the counts judge the wrong steps.

One rule of `Executor::prune` is not mirrored, because no walk reaches it. Since #10570 the core also keeps the index of a snapshot the host has let go of, with no live request on it, while a node of the work live requests wait on is on it: a run that a lookup on another snapshot joined. An edit back to that snapshot's inputs then re-opens the kept index where the account says it inherits. `Forget`, the only move that lets go of a snapshot, is offered by the branches alphabet alone, whose family, two cells, has no section, so that alphabet offers no `Turn` or `Wait`, and each `Run` ends with nothing in progress: no section, and no ring, since neither cell reads a node that reads it. A join is made only where a lookup is stepped, and only a turn steps one (`Executor::advance`; `look_up` and `resume_reader` only queue it), so no join outlives the `Run` that made it, and at every call that prunes, the work live requests wait on lies on snapshots they are on. A scratch census at #10570's step-7 commit confirmed it: the gate's and the wider branches walks join across snapshots, and in no session does `prune` keep an index the account drops. A walk that offers `Forget` together with `Turn` or `Wait`, or on a family with a ring, must mirror the rule in `Driver::prune` first.

Each walk counts what it reached (`reached.rs`), and its gate test fails where a count it must reach is zero, so a walk that passes without reaching what it is for shows.

## Families and walks

Each family is one design (`families.rs`); each walk of it is one gate test (`gate.rs`). "Chain" asks on the latest snapshot and on edits of it, and ends the oldest request; "branches" adds edits from any held snapshot, `Forget` and any end; "requests" stays on one snapshot and its one edit and adds `Replace` and any end; "budgets" adds paths budgets of 0 to 3. `u` is an input nothing reads.

| Family | Design | Walked as | What it is for |
|---|---|---|---|
| two cells, one reading the other | `x = cell[a]`, `y = cell[x, b]` | chain, 5 moves; requests, 4 moves; branches, 3 moves after `open [x]; run; open [x] on a := 2`; chain with four requests live, 3 moves after `open [y]; run; open [y] on a := 2` | the kept set, dirtying, settling; told once; ends and replaced demands; an index dropped and made again; an edit onto a snapshot that has an index; a confirmation paused and resumed; three unfinished generations in a row |
| two cells apart | `x = cell[a]`, `y = cell[b]` | budgets, 3 moves | one request's budget never ending or starving another; nothing told after a budget's end; an entry only the source's demand kept |
| a reader deferred behind an earlier read | `q0 = cell[k]`, `q = cell[q0]`, `d = cell[b]`, `x = cell[q, d]` | chain, 5 moves | an entry the confirmation defers, and its readers made dirty |
| a cell an edit leaves as it was | `x = cell[a] / ten`, `y = cell[x, b]` | chain, 4 moves | a cutoff: what x read changes, x answers as before, and y is not resolved again |
| a measure over a shape | `s = shape(side)`, `m = measure(s)` | chain with turns and waits, 5 moves; requests with turns, waits and `Replace`, 4 moves; requests, 3 moves after `open [m]; turn; open [m] on u := 1` | a turn leaves a section running: an entry the source was answering again when its child was made; a demand replaced and a request ended against a running section; a lookup meeting the run of the box its source's turn left running, and joining it; the joined run's own request ended while the joiner waits; the joiner's demand replaced |
| a picker leaving a costly arm | `f = cell[d]`, `arms { [0] = shape(bs), [1] = cell[est] }`, `r = picker(f, arms)`, `ri = picker(d, arms)` | chain over `[r]`, `[ri]` and the edits `d := 1 and bs := 3`, `u := 1`, 4 moves | reader-first after one edit and over two: a picker turned away from a box whose side changed with it |
| a picker beside a held shape | the pickers' `f`, `arms`, `r`, and `sc = cell[side]`, `sc2 = cell[sc]`, `s = shape(sc2)`, every side different | chain, 3 moves after `open [r, s]; run; open [r, s] on the edit of a, bs and side; turn` | the source's confirmation held on s's section with the arm already deferred: an entry the source deferred, one passed over at a walk's end, the source's altered nodes carried to its child |
| a picker leaving an arm over a shape | `arms { [0] = measure(box), box = shape(bs), [1] = cell[est] }` | chain, 4 moves; work not judged | the finding below: the boxes no demand needed are counted |
| a cell past a depth setting | `g { t = cell[t0] }`, `q = cell[g/t]`, under a depth setting of 1 | chain over the settings 1, 2 and 3, 5 moves | "unfinished work is inherited too" read per entry, with no section; a limit setting changed across an unfinished inheritance |
| a call declaring its child | `m = call([i], calls)` declaring one child while `on` | chain, 4 moves | a declarer inherited with its child: answering alike with another record of children; a child answered again as its declarer's run declares it |
| a solve, its solved part, and a probe | `s = solve(t; c)`, `t = solved_int(s)`, `c = cell[t, k]`, and a probe over `v` reading `pv = cell[v, k]` and `w = cell[k]` | chain, 4 moves | a view-opener inherited with what its views read outside them; the probe's dependence flags told alike when computed, found in the store and inherited |
| a ring that an input opens | `p = cell[g, q]`, `q = cell[p, a]`, `r = cell[p]`: a ring while `g` is present | chain, 4 moves; requests over `[p]`, `[q]`, `[p, q]`, `[]`, 4 moves | "cycle" the same from either entry, in every order and split; answers no snapshot inherits |

Six more families (two shapes of one side; a sibling no demand reaches; twins asked reader first; a solve beside a cell an edit leaves as it was; two instances of one solve; a trial that makes a box) and their eight walks are described in `eval-core-no-extra-work`.

A walk's counts say what it reached. Each gate test lists the ones its walk must reach: among them a stale answer was possible (an answer told on a snapshot that inherited, at a path its source had told otherwise), told from what was inherited (with no body run and no store lookup), an unfinished source, three unfinished generations, a source with a section in flight, an end that mattered, a paused confirmation resumed, an index dropped and made again, a budget end beside a live request, a run in flight joined (a turn or a run that starts no body for a request whose box another request's run has in flight), a box a careless core would make, a bound below the paths downstream of the change (a cutoff), a probe's log with a read that depended and one that did not.

## Coverage record

Last confirmed on 2026-12-09 against the code of `task/10571` at its commit "amend: Reruns::rerun decides whether a finished run is re-run and counts both re-run counters (task 10571)", the last code commit of #10571's review amendments, which lands on main with #10571 (#10571's sync commit): every walk passed with its required counts above zero. They passed again, with every required count above zero, at the commit "Merge main into task/10571 (#11503 and the trial-truth check)", which brought main's #11503 into `task/10571` and changed no covered function. Since its step-10 commit, where the record below was first written, #10571 changed in the covered files only the doc of `Core::selected_store`, which no walk reads; `Entry` in `index.rs`, which gained the claim of the result an answer is (step-18, Leo's ruling of esc-10571-3), a field no listed function reads; `counters.rs`, which gained `reruns_not_compared_by_bits` (step-20), a counter no walk reads; and, in `executor.rs`, the re-run call sites of `finish` and `hand_over` and the call sites of `found`, `pass_on` and `defer` (steps 16, 18 and 20, and `finish`'s again in the review amendment), none of them a function the record lists. #10571 changed no function a row of "Shown to fail" breaks, so none was applied again: in `executor.rs`, `start` hands a sampled body a transcript, `finish` hands every finished run to `Reruns::rerun`, which re-runs one that was sampled and claimed its result deterministic, `hand_over` offers a finished section first to the re-run waiting on it, and `Drop` discards re-runs; `deliver_one`, `turn`, `run`, `drain` and `tell` are unchanged, and a re-run's section is counted as running by `turn` because it runs in `InFlight` as any section does. The walks' cores do not set `Builder::rerun_claims`, so they reach no re-run (see "Not covered"). Before #10571 it was last confirmed on 2026-12-09 against the code of `task/11503` at its commit "amend: the joined walk is the measure requests walk after a join, and a setup walk says its setup", where the `InProgress::joinable` variant of "Shown to fail" was applied again; #11503 changed no line of the covered source but `Core::evaluate`'s doc comment, and its `InProgress::joinable` and `awaited_work` variants were applied at its step-3 commit. Before #11503 it was last confirmed on 2026-12-08 against the code of `task/10570` at its commit "amend: one fold kind shared by growth.rs and joining.rs; the ring test named after what it pins (task 10570)", where the variant over the one function of "Shown to fail" that #10570 changed was applied again, as it had been at #10570's step-7 and step-10 commits. The record was first confirmed against the crate source of main `61a1b4ce4e` (the sync commit of `task/t1-snapshot-function-check`), where each variant under "Shown to fail" was applied; #10570 changed no line the other variants break. A task branch is rebased before it lands, so the record names the sync commit by its merge: `git log -1 --format=%H --grep='^Merge task/10571 into main' main`. That probe prints nothing until the merge is on main, and the `git diff` below then fails on an empty revision.

The check describes these, in `crates/reify-eval-core/src/`:

| File | What |
|---|---|
| `host.rs` | `Core::snapshot`, `evaluate`, `replace_demand`, `end`, `take_events`, `turn`, `wait`, `run`, `drain`: the calls the moves make |
| `snapshot.rs` | `Snapshot::edit` (a snapshot edited to inputs the core has is that snapshot), `Edited`, the tokens by which a held value keeps its snapshot's index |
| `executor.rs` | `evaluate`, `inheriting`, `end`, `replace_demand`, `release`, `prune` (a snapshot's index kept while it is held, while a live request is on it, or while a node of `awaited_work` is on it; a node in progress on a dropped snapshot is `index::lost`, since every place a node loses a waiter runs a drop pass, which keeps only `awaited_work`), `demand`, `needed`, `awaited_work` (the one reach every drop pass keeps, `drop_work_not_awaited`, and `prune` keeps indexes for: from the nodes `needed` and the nodes `break_rings` last started again, `restarted`, which the next `drop_unwanted_work` lets go of), `turn`, `wait`, `run`, `drain`, `deliver_one`, `recheck`, `step_confirmer`, `answer_again`, `walk_on`, `walk_on_snapshot`, `walk_ended`, `drop_unwanted_work`, `drop_work_not_awaited`, `drop_work_if_unwanted` (the work dropped where a node has just lost a waiter, if that node is now unwanted), the `Ask::Read` arm of `advance` (a run's joiners released at its request, and the run dropped there when nothing else waits on it), `break_rings`, `refuse_stuck`, `charge_resolution`, `tell` |
| `kept.rs` | `inherits`, `take_over` |
| `confirm.rs` | `Walk`: `start` (what it takes over of a source walk that had not ended), `behind`, `next`, `decide`, `as_it_was_before`, `as_it_was`, `defer`, `settled`, `passed_over`, `left_index`; `Change::between`; `Confirmer::check` |
| `confirming.rs` | `Confirming`: `start`, `is_paused`, `forget`, `walk_on`, `end`, `settled`, `dropped`, `recheck`, `step` |
| `index.rs` | `Indexes::inherit`, `keep_demand`, `release_keeper`, `remove_unconfirmed`, `not_live`, `prune`; `Index::add_keeper`, `remove_keeper`, `keep`, `unkeep`, `file`, `entry` (an inherited entry not yet confirmed is not served), `Order`, `kept_readers`, `left_out` |
| `requests.rs` | `Requests`: `open`, `demand`, `want`, `settle`, `replace_demand`, `end`, `charge`, `any_on`, `demands_on` |
| `budget.rs`, `demand.rs` | `Budget`, `Allowance::spend_path`; `Demand`, a set of paths |
| `limit_check.rs` | `changed_by_settings` |
| `cycle.rs`, `waits.rs` | rings of waits broken at rest; what a live request waits on (`Waits::reach`); `Waits::reaches`, which keeps a lookup from joining a run that waits on it; both walk the wait relation by one stack walk, `walk` |
| `in_progress.rs` | `InProgress`: the runs in flight a lookup at a key where nothing is filed follows (the request a run made there) or joins (a run standing there), on whichever snapshot: a join is a wait, lookup → run, released as the run makes its request there or ends |
| `counters.rs` | `paths_resolved`, `store_lookups`, `index_entries_touched`, `body_runs`, which the work checks and counts read |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/10571 into main' main)" -- crates/reify-eval-core/src/{host,snapshot,executor,kept,confirm,confirming,index,requests,budget,demand,limit_check,cycle,waits,in_progress,counters}.rs
```

If it prints anything, read the diff against this record before trusting a pass. Move the sync commit forward only after you have confirmed, at the new commit, that the walks still reach the code that changed: the check passes, each walk's required counts are above zero, and for a change to a rule the variant for that rule under "Shown to fail" still fails. Use `/maintain-formal-verification-skill` to do that as a pass of its own.

## Shown to fail

Each of these was applied to the crate's source as a scratch change, the gate walks were run, and the change was dropped, on 2026-12-08 with the crate source of main `61a1b4ce4e`. There are 34 variants: 32 applied in one uniform pass, each built into a test binary of its own; the `kept::take_over` row, applied by a reader who followed this skill cold; and the `InProgress::joinable` row, applied on 2026-12-09 at #11503's step-3 commit, which added the count that catches it, and again at #11503's last code commit. The gate catches 32. The one row over a function #10570 changed, `awaited_work`'s, was applied again in its present form at #10570's step-7 commit, again at its step-10 commit, after `prune` stopped dropping work itself, and again at its last code commit, after `awaited_work` took in the nodes `break_rings` last started again; #10570 changed no line the other rows break. #11503 applied it once more at its step-3 commit; it changed no line of `src` but a doc comment. "Told" is what the printed session's last line says. Where several walks catch a variant, the ones named are the first to fail in the order of `gate.rs`, and the count is of all that fail.

**What a new snapshot inherits, and how it is confirmed**

| Broken variant | Caught by |
|---|---|
| `Indexes::inherit` copies every entry of the source, not the kept ones | two-cells chain and seven more walks, P1: `open [y]; open [x]; run; end request 1; open [x] on a := 2`, then the probe is told y = 11 on the edited snapshot where the reference gives 12 |
| `Index::unkeep` leaves in the index an inherited entry nothing keeps any more (in two forms) | two-cells chain and thirteen more, P1: `open [y]; run; open [x] on a := 2`, then the probe is told y = 11 where the reference gives 12 |
| `Index::file` does not link a kept answer as a reader of what it read | sixteen walks, P1: `open [x]; run; open [x] on a := 2` is told x = 1 where the reference gives 2 |
| `Walk::start` does not make dirty the readers of a changed input | fifteen walks, P1, by the same session |
| `Walk::settled` does not make dirty the readers of a node answered again with another content | ten walks, P1: `open [y]; run; open [y] on a := 2` is told y = 11 where the reference gives 12 |
| `Walk::defer` does not make dirty the readers of the entry it defers | deferred-reader chain only, P1: `open [x]; run; open [x] on b := 2` is told x = 11 where the reference gives 12 |
| `Confirming::end` does not remove the entries passed over | held-shape walk only, P1: after the setup, `open [arms/[0]]` on the snapshot whose confirmation is held is told a box of volume 125 where the reference gives 216 |
| `kept::take_over` does not count the node of an entry it removed (left out, or its limit check changed) as a place that changed | depth chain and ring chain, P1: `open [q]; run; open [q] on depth := 3` is told "blocked by" where the reference gives 4 |
| `kept::inherits` never inherits | sixteen walks: eleven by P8 (`open [x]; run; open [x] on a := 2; run` resolves 2 paths where the change accounts for 1), five by "told from what was inherited" left at zero |
| `Executor::walk_on_snapshot` takes on a paused confirmation | every walk: the core panics "a paused walk is not taken on" after `open [x]; open [x] on a := 2; end request 1; end request 2` |
| `Executor::answer_again` waits on a declarer that is running for a child its run declared | call chain only, P1: `open [m]; run; open [m] on i := 2` is told "cycle" where the reference gives 3 |
| `Walk::settled` does not make dirty the inherited entries at the steps where two records of declared children differ | call chain only, P1: `open [m]; run; open [m] on on := false; open [m's child]` is told 0 where the reference gives absent |
| `Confirmer::check` skips what the entry's views read outside them | solve chain only, P1: `open [s]; run; open [s] on k := -2` is told the candidate 1 where the reference gives 2 |

**Unfinished work inherited (contract 4.4, "unfinished work is inherited too")**

| Broken variant | Caught by |
|---|---|
| `Walk::start` restarts from the outstanding inputs alone (the reading of that sentence that looks no further than inputs): the source walk's dirty, deferred and working entries are not made dirty again | held-shape walk, depth chain and ring chain. Depth chain, P1: `open [q]; run; open [q] on depth := 3; open [q] on depth := 2` is told "blocked by" where the reference gives 4. Held-shape walk, P1: after the setup, `open [r, s] on u := 1` is told a box of volume 1 where the reference gives 8 |
| `Walk::behind` leaves out the entries the source was working on | measure chain, P1: `open [m]; run; open [m] on side := 2; turn; open [m] on u := 1` is told m = 1 where the reference gives 8; held-shape walk too |
| `Walk::behind` leaves out the entries the source deferred | held-shape walk only, P1: after the setup, `open [arms/[0]] on u := 1` is told a box of volume 125 where the reference gives 216 |
| `Walk::start` drops the source walk's changed inputs | costly-arm chain only, P7: `open [ri]; run; open [ri] on d := 1 and bs := 3; open [ri] on u := 1` makes a box of side 3 that no demand needs |
| `Walk::start` drops the nodes the source walk found altered | held-shape walk only, P7: after the setup, `open [r, s] on u := 1` makes a box of side 6 that no demand needs |
| `Walk::as_it_was` ignores the altered nodes | costly-arm chain, P8: `open [r]; run; open [r] on d := 1 and bs := 3; run` resolves 4 paths where the change accounts for 3; held-shape walk, P7 |

**Requests, ends, replaced demands and budgets**

| Broken variant | Caught by |
|---|---|
| `Requests::unwant` forgets a node for every request that wants it | every walk: after `open [x]; open [x]; end request 1` the core panics "at rest with no ring of waits left, live requests still want" |
| `Executor::awaited_work`, the one reach every drop pass keeps (`drop_work_not_awaited`) and `prune` keeps indexes for, holds only the nodes wanted themselves and those `break_rings` last started again, not what they wait on | seventeen walks, by the same session and panic. Before #10570 the row broke `drop_unwanted_work` itself; in this form it was applied at #10570's step-7 commit, and every gate walk but the four-snapshots-deep chain failed, and again at #10570's step-10 commit and at its last code commit, where the same tests failed as at the step-7 commit, each with that panic: those sixteen gate walks and `sessions::tests::a_session_of_offered_moves_is_among_those_a_walk_enumerates`. Applied at #11503's step-3 commit it failed the same tests by the same panic, and #11503's joined measure walk with its enumerates test too (`open [m]; turn; open [m] on u := 1; end request 1`); the four-snapshots-deep chain passed, as before |
| `Index::remove_keeper` unkeeps a path at the first keeper released | sixteen walks: the core panics "a keeper taken from a path was added to it" as the probe of a session of no moves ends its request |
| `Requests::end_id` leaves an ended request's wants | every walk, P3: `open [x]; end request 1`, then the run tells request 1, which is not live |
| `Requests::replace_demand` counts every path of the new demand as added | two-cells requests and two more, P3: `open [x]; run; replace with [x, y]` tells x again |
| `Executor::replace_demand` does not tell a newly demanded path that is already answered | two-cells requests and two more, P3: `open [y]; run; replace with [x]` leaves the core idle with x untold |
| `Executor::replace_demand` does not release the paths dropped from the demand | measure requests only, P7: `open [m]; run; open [m] on side := 2; replace with []` makes a box of side 2 that no demand needs |
| `Executor::demand` tells an answered path to a request its budget has ended | budgets walk only, P4: `open [y]; run; open [x, y] with a budget of 0` tells y after the end |
| `Executor::charge_resolution` charges only the requests that want the resolved path itself; `Allowance::spend_path` allows one path more than the budget | budgets walk only, P4: the first request, for `[x]` with a budget of 1, is not ended where a fresh reference resolves 2 |
| `Executor::charge_resolution` charges every request on the snapshot | budgets walk only, P4: `open [x] with a budget of 2; open [y]` ends request 1 for its budget though 2 is what its demand needs |

**Joining a run in flight (contract 10)**

| Broken variant | Caught by |
|---|---|
| `InProgress::joinable` never finds a run: a lookup that meets a run in flight misses and starts its own | the three measure walks only, by "a run in flight joined" left at zero, every answer right, and the three tests of `reached.rs` that pin a join (`open [m]; turn; open [m] on u := 1`, then a turn or a run; `open [m]; turn; open [] on u := 1; turn; replace request 2 with [m]; turn`: each starts a body where the real core starts none). A join changes no answer, only work, so no walk fails by P1 or a panic, and every walk counted no join |

**Not caught**, by the gate or by the wider walks (one move longer, 2026-12-08), two:

- **`Executor::work` does not settle a confirmed entry in its walk** (the `Work::Confirmed` arm without `Confirming::settled`). Every answer stays right: the walk finds the entry stalled, defers it and re-checks its readers, so only re-checks grow, and a re-check that confirms resolves no path. Five tests of the `eval_core` binary catch it by their counts (run under it on 2026-12-08): `inheritance::work_after_an_edit_stops_where_content_is_unchanged`, `inheritance::inheritance_meets_g1_and_the_reader_first_rule_together`, `inheritance::scope_gaining_a_member_compares_one_declaration_per_child_and_touches_nothing_below`, `inherited_unfinished::an_edit_while_the_parent_s_confirmation_is_unfinished_costs_work_independent_of_n` and `inherited_view_openers::independent_solve_groups_fail_and_resolve_independently`.
- **`Walk::decide` takes the frontier as the decided entry's own order, ignoring the entries being worked on.** It can change a decision only where an inherited entry is being worked on for a fresh reader, not as the walk's own entry, and lies below the entry decided on; that needs a section in flight and a path whose lookup re-checks the entry, and no family has one. It would change work, not an answer. Nothing else in the `eval_core` binary catches it either: the whole binary passed under it on 2026-12-08 (547 passed, `must_not_compile` left out).

What the 32 caught do not show: a variant that changes only how many index entries are touched or how often the store is probed, with every path resolved as before, passes this check. The growth tests of `tests/eval_core/inheritance.rs` and its siblings are the check for those.

**The cargo-mutants pass (task #11513, provisional: tallies as each run completes).** cargo-mutants 27.1.0, on 2026-12-10, over the crate source of main `f459d114a5`. That source is the same at `a860d983c6`, the main the task branch was rebased onto mid-pass, and it matches the coverage record's sync commit. The runs used the gate alone (`--test eval_core -- snapshot_function::gate`, its 31 tests), in cargo-mutants' copy mode with four jobs, so the worktree's `src` was never touched. The test timeout was 942 s: five times the unchanged tree's 188 s baseline, with a 900 s floor. "Unviable" means the mutant does not compile. A timeout's note says how many gate tests had already failed when it was cut off, and which walks were still running. The re-run of each timeout with a longer bound is recorded with the classification.

- `confirm.rs`: 79 mutants: 30 caught, 26 missed, 15 unviable, 8 timed out.
  - Missed:
    - `Change::between`: `==` in place of `!=` in the declaration comparison.
    - `Walk::dirty_back_readers` and `Walk::dirty_back_readers_of` doing nothing (back readers: #11140).
    - `Walk::current` always none; `Walk::is_working` always false; `Walk::is_working_on` always true.
    - `Walk::decide`: `*=` in place of `+=` in counting the readers looked at; `||` in place of `&&`, and `!=` in place of `==`, in finding that the reader is the decided entry's declarer (`Decision::RecheckDeclaredBy`).
    - `Walk::as_it_was_before`: always false; its changed-input guard always true; `!` deleted before `as_it_was`.
    - `Walk::as_it_was`, the frontier rule (#11506 owns the frontier's fold in `Walk::decide`): always false; `&&` in place of `||` in its unsettled test; `||` in place of `&&`, `!` deleted, and `>`, `==` or `<=` in place of `<` in its unconfirmed arm.
    - `Walk::settled`: doing nothing; `!` deleted in its test of differing children.
    - `Walk::defer`: `!=` in place of `==` in clearing `current`.
    - `Confirmer::check`: its `declares_again` match guard always false.
    - `Confirmer::declares_again` (#11140): always false; `||` in place of `&&`, and `!=` in place of `==`, in its recorded-child test.
  - Timed out:
    - With no gate test failed:
      - `Walk::is_working_on` always false (the held-shape walk and the two-cells requests walk still running).
      - `Walk::left_index` doing nothing, and `Walk::working` empty (the two-cells chain, requests and budgets walks still running).
      - `Walk::next`: `==` in place of `!=` in its risen-key test (22 walks still running).
      - `Walk::next`: `||` in place of `&&` in its working-or-deferred test (the two-cells chain and requests walks).
      - `Confirmer::check`: `*=` in place of `+=` on `next` (21 walks still running). By reading, `next` stays at 0 while the first read is as it was, so a re-check never ends.
    - With gate tests failed first, so caught by the gate as well:
      - `Walk::next` always none (17 failed).
      - `Walk::defer` doing nothing (2 failed).
- `confirming.rs`: 46 mutants: 24 caught, 8 missed, 10 unviable, 4 timed out. None of the missed is one of #11049's branches: the gate caught every mutant of `covering`.
  - Missed:
    - `Confirming::is_paused` always false. This also disarms `walk_on`'s assertion that a paused walk is not taken on.
    - `Confirming::assert_walk_matches_index` doing nothing.
    - `Confirming::forget` doing nothing.
    - `Confirming::is_current`: always true; always false; `!=` in place of `==`.
    - `Confirming::settled` doing nothing.
    - `Confirming::rechecks` empty.
  - Timed out, with no gate test failed:
    - `Confirming::dropped` doing nothing (the held-shape walk and the two-cells requests walk still running).
    - `Confirming::walk_on`: `!` deleted in `moved` (nine walks still running).
    - `Confirming::working` empty (the two-cells chain walk still running).
    - `Confirming::end` doing nothing (23 walks still running).
- `budget.rs`: 10 mutants: 7 caught, 1 missed, 2 unviable, 0 timed out.
  - Missed: `Allowance::is_bounded` always true.
- `kept.rs`: 8 mutants: 2 caught, 0 missed, 1 unviable, 5 timed out. The gate ran in 160 to 290 s under this run's other mutants, so these five are well past the host's load.
  - Timed out, with no gate test failed (the two-cells chain and two-cells requests walks still running in each):
    - `kept::inherits`: always true; `||` in place of `&&`.
    - `kept::take_over`: `*=` in place of `+=` on `removed`, at the keepers released and at the entries removed. By reading, `removed` feeds only `index_entries_touched`.
  - Timed out, with gate tests failed first, so caught by the gate as well:
    - `kept::take_over`: `-=` in place of `+=` on `removed` at the entries removed (4 failed: the depth chain and the ring walks).
- `requests.rs`: 51 mutants: 26 caught, 6 missed, 14 unviable, 5 timed out. In every timeout of this run, `kept.rs`'s included, the two-cells chain walk was among those still running, also where other walks had already failed, at a host load of 190 to 230; the 942 s bound is tight for that walk at such a load.
  - Missed:
    - `Requests::any_on` always true.
    - `Requests::wanting_any` empty.
    - `CountOn::remove`: doing nothing; `+=` or `/=` in place of `-=`. Each leaves a snapshot counted as having a live request after its last one ends.
    - `CountOn::any` always true.
  - Timed out, with no gate test failed:
    - `Requests::any_bounded_on` always true (the budgets walk and the two two-cells walks still running).
  - Timed out, with gate tests failed first, so caught by the gate as well:
    - `Requests::is_live` always true (1 failed: the budgets walk).
    - `Requests::snapshot_of` always none (5 failed).
    - `Requests::any_bounded_on` always false (1 failed: the budgets walk).
    - `Requests::charge` charging nothing (1 failed: the budgets walk).

The task branch was then rebased onto main `4347062fe5`. The crate source did not change, but that main brought `eval-core-no-extra-work`'s run checks (R0 to R7) into the gate walks, and eight walks of its own families (`gate_runs.rs`). So `snapshot.rs`, `limit_check.rs` and the runs after them were measured against that gate: 48 tests, which passed cargo-mutants' own baseline in 217 s, with a 1800 s test timeout. The whole-binary screen re-runs every mutant the earlier runs missed against that binary, its gate included.

- `snapshot.rs`: 38 mutants: 5 caught, 10 missed, 23 unviable, 0 timed out. Sixteen of the unviable replace `SnapshotTokens::lock` with a `MutexGuard` built from nothing.
  - Missed:
    - `SnapshotTokens::token`: a new token for each value, shared with no other value of the snapshot.
    - `SnapshotTokens::is_held`: always true; always false; `==`, `>=` or `<` in place of `>`.
    - `SnapshotTokens::forget_unheld`: doing nothing; `==`, `>=` or `<` in place of `>`.
- `limit_check.rs`: 33 mutants: 12 caught, 17 missed, 4 unviable, 0 timed out. No family has a children setting: the depth family edits only the depth setting. With the depth setting alone changed, `depth_changed` is always true and `children_changed` always false. Several of the missed mutants cannot change anything under that condition.
  - Missed:
    - `children`: `!` deleted before `declares_more_than`; the failure's `content` field not set, or its `outcome` field not set (left as the entry's own).
    - `declares_more_than`: always true; always false; `!` deleted before `kind.is_out` and before `by_run.contains`.
    - `changed_by_settings`: `*=` in place of `+=` on `looked`, which only the index-entries-touched count reads.
    - `comes_out_otherwise`: always true; `==` in place of `!=` in `children_changed`; `||` in place of `&&` in `deep_now`; `||` in place of `&&` between `depth_changed` and its failures; `||` in place of `&&`, and `&&` in place of `||`, in the children arm; in the view-opener arm, `&&` in place of the `||` that joins it, `&&` in place of `||` between the two settings, and `||` in place of `&&` before `opened_view`.

Midway through the `executor.rs` run the task branch was rebased onto main `eada22952c`, which carries #10571 and moves the coverage record's sync commit to its merge. At that main, the seven files above are byte-identical to `f459d114a5`. So is the body of every covered `executor.rs` function but `advance`, and `advance`'s `Ask::Read` arm reads the same, 21 lines lower. The results above stand. The `executor.rs` mutants not yet run, and all of `index.rs`, run at `eada22952c`.

- `executor.rs`, the functions the coverage record names, and `advance` in its `Ask::Read` arm alone: 65 mutants: 34 caught, 9 missed, 6 unviable, 16 timed out. 41 ran at `f459d114a5` and 24 at `eada22952c`, against the gate of each. Per function: evaluate 1, inheriting 2, end 1, replace_demand 1, release 1, prune 3, demand 3, needed 2, awaited_work 2, turn 5, wait 1, run 2, drain 4, deliver_one 3, recheck 1, step_confirmer 1, answer_again 6, walk_on 3, walk_on_snapshot 3, walk_ended 2, drop_unwanted_work 1, drop_work_not_awaited 2, drop_work_if_unwanted 2, break_rings 3, refuse_stuck 1, charge_resolution 4, tell 3, and `advance`'s two mutants in that arm (`!` deleted in `released`, missed; `||` in place of `&&` before `drop_work_if_unwanted`, caught). Not run: every other function of `executor.rs` and `executor/openers.rs`; `advance` outside that arm (its body replaced, the `!` before `take_poll`, the two match guards of the view-read refusal); and `Executor::work`, whose `Work::Confirmed` arm the first "Not caught" bullet above covers.
  - Missed:
    - `Executor::drain`: `<` in place of `>` on the pending releases, so a release still pending is never taken in.
    - `Executor::prune` doing nothing.
    - `Executor::drop_work_if_unwanted` always false.
    - `Executor::answer_again`: the match guard `!self.answered(parent) && !declared_by_run` always false.
    - `Executor::walk_on_snapshot`: `!` deleted before `in_progress`, so the entries passed as stalled are those still in progress.
    - `Executor::refuse_stuck` doing nothing.
    - `Executor::advance`, `Ask::Read` arm: `!` deleted in `released`, so a run's joiners released at its request are taken as none, and none as some.
    - `Executor::tell`: the `debug_mode` match guard always true; always false.
  - Also missed, not covered and selected only because cargo-mutants' `-F` cannot leave out a function-scoped "delete field" mutant: `Executor::work_out` building its `Entry` without `reads`, and without `run_declarers` (both at both sources).
  - Timed out, with no gate test failed. Each but two is a hang by reading:
    - `Executor::turn`: `>=` in place of `>` on the running sections: `turn` returns `SectionsRunning(0)`, never `Idle`, and `run` waits forever.
    - `Executor::drain`: `==` or `>=` in place of `>` on the pending releases: with none pending, `drain` blocks in `resources.receive()`.
    - `Executor::walk_on` always true; `Executor::walk_on_snapshot` always true; `Executor::break_rings` always true: `turn`'s loop never ends.
    - `Executor::deliver_one`: always true, so `drain`'s loop never ends; always false, and `!=` in place of `==`, so a running section is never delivered and `run` loops on `SectionsRunning`.
    - Not a hang by reading: `Executor::drain` doing nothing (47 of the 48 gate tests passed, the two-cells chain walk still running); `Executor::break_rings`: `&&` in place of `||` in its lookup-or-re-check test (47 passed, the two-cells chain walk still running).
  - Timed out, with gate tests failed first, so caught by the gate as well:
    - `Executor::turn`: `==` in place of `>` (9 failed); `!` deleted before `break_rings` (1 failed).
    - `Executor::run`: `==` in place of `!=` (3 failed).
    - `Executor::answer_again`: `!` deleted before `declared_by_run` (1 failed).
    - `Executor::break_rings` always false (3 failed).
- `index.rs`, the functions the coverage record names (at `eada22952c`), `Order` read as `Entry::order`, its one mutant: 48 mutants: 34 caught, 6 missed, 8 unviable, 0 timed out. Per function: `Indexes::inherit` 1, `keep_demand` 1, `release_keeper` 2, `remove_unconfirmed` 2, `not_live` 3, `prune` 3; `Index::add_keeper` 4, `remove_keeper` 9, `keep` 2, `unkeep` 7, `file` 7, `entry` 2, `kept_readers` 2, `left_out` 2; `Entry::order` 1. Not run: the namesakes the record does not name (`Index::remove_unconfirmed`, `Indexes::file`) and every other function of `index.rs`.
  - Missed:
    - `Index::remove_keeper`: `*=` in place of `+=` on `removed`, which only the index-entries-touched count reads.
    - `Index::unkeep`: `||` in place of `&&` in noting an entry that left as back-read.
    - `Index::file`: `!` deleted before `new_back_reads.contains`, so a back reader is forgotten where it still reads and kept where it no longer does; `*=` in place of `+=` on `touched`, which only the index-entries-touched count reads.
    - `Indexes::not_live` always empty; `Indexes::prune` always empty.
  - Also missed, selected as the `work_out` pair was: `Entry::supposed` without its `declaration`.

To apply a variant again: make the edit, run the command under "Run it", read the printed session against the row, and `git checkout -- crates/reify-eval-core/src`.

## Reading a failure

A failure prints the check that failed, the family, each snapshot of the session as the edits that made it, the host's moves numbered, the closing probe's steps after them, and what was told against what the reference gives. It is one of the shortest such sessions, because sessions are walked shortest first. To replay it by hand, make the same calls on one core; `tests/eval_core/inherited_unfinished.rs` and `inheritance.rs` have tests of that shape, and `snapshot_function/driver.rs::Driver::play` shows the call each move is.

Real fault or fault in the check:

- **Suspect the core** on "P1": the reference's answer is what you expect from the design, and the answer told is one an earlier snapshot of the session had. That is a stale answer. On "P3" or a panic "live requests still want": a request was left unanswered or disturbed by another's end.
- **Suspect the check** when the reference's answer looks wrong too (a family's design in `families.rs`, or a toy kind in `tests/eval_core/toy.rs`, changed), or when the failure is "the walk left these counts at zero": a walk no longer reaches what it is for. Find out why before touching a required count in `gate.rs`.
- **"Work follows the change" or "no box for a reader that left"** fails where the core did work the edit does not account for, or where the driver's account of what inherited no longer matches `Executor::inheriting` and `Executor::prune`. Check the account first if those changed.
- **"The same moves, the same events"** fails where something other than the order of the host's calls decides what the core tells. Check whether the change made a finished section arrive outside `wait` and `drain`.
- The reference interpreter follows the core's own rules for children a running body declares and for a view inside a view, so it cannot witness a fault in those rules.

**A finding stays a finding.** A failure under your own change is a fault in that change. If the code on main breaks a check, do not weaken a family, a check or a count, and do not fix the core in the same breath. Report the printed session, search the task store for it (`search_tasks`, and `get_task` on ids you were given), and bring it to Leo. Only Leo changes `docs/evaluation-core-contract.md`.

## When a change is intended

- **What a new snapshot inherits, or how it is confirmed**: the answers must still agree. Add an edit or a family in which the new rule decides something between two snapshots, give its walk a setup that reaches the state, and show that removing the rule from the source makes the walk fail. Add the row to "Shown to fail".
- **A new host call, or a new way to leave work unfinished**: add the move to `moves.rs` and `Driver::play`, say when it is offered, and add it to an alphabet. A move the walk never makes is not covered.
- **`kept::inherits`, `Executor::inheriting` or `Executor::prune`**: mirror the change in `Driver::open` and `Driver::prune`, and check the driver's unit tests of its account.
- **A change to what counts as work**: the bound of "work follows the change" is in `meaning.rs::Rework`. A change that lets the core do less is fine; one that needs more is a change to contract 4.4's last paragraphs and is Leo's.
- **A change after which an answer differs from the reference**: that is a change to what a snapshot means. The reference interpreter, and the contract it follows, is the authority; bring it to Leo before touching a family or the reference.
- **A row of "Shown to fail" whose function you changed**: apply the variant again and see it fail. Where the rule it breaks is gone, take the row out and say so in the commit message. The store-validity skill has rows for some of the same functions (`kept::take_over`, `Walk::settled`, `Confirmer::check`, `Walk::start`): bring both tables into line.
- **Cost**: a walk grows with the power N of the number of moves offered. Prefer a setup and a narrowed alphabet over length, and a few thousand sessions a walk. Keep the gate near its present time, and keep each wider test well under the heavy ceiling.
- **A new family** takes one case of `Design` (`family.rs`), which decides how its walks are judged:
  - `NotPlain`, for a design with a call, a view-opener, a ring, or an edit of a limit setting: P4's budget rules that need what a fresh reference resolves are not applied, and no work check is: not P7, P8, or "nothing read changed, nothing done".
  - `PlainWithADeepBranch`, for a plain design with a node more than one read below a reader that can leave it: P4 applies; P7, P8 and "nothing read changed, nothing done" do not, and the boxes no demand needed are counted instead (see "A finding the walk records").
  - `Plain` otherwise: every check applies.

  The family gets a walk in `gate.rs` with the counts it must reach, and a test in `snapshot_function_wider.rs` that walks it one move longer. It also says what `family.rs` asks for the run checks (its one-computation groups, the rules asserted, a solve's runs per edit): see `eval-core-no-extra-work`, which also says where a new walk goes and what it may cost.

## A finding the walk records

**Reader-first is applied one read deep.** Contract 4.4 says the core "never brings a node up to date on behalf of a reader whose earlier reads have changed", so as not to "compute a branch the reader is about to leave: an FEA behind an `if` that has just gone the other way". `confirm.rs::Walk::decide` asks only the direct kept readers of the entry it decides on. Where a picker leaves an arm whose value is a measure of a box, and the same edit changes the box's side, the measure is spared and the box is built again with its new side, though no request needs it. No answer is wrong. Found on 2026-12-08 at main `61a1b4ce4e` and reported to Leo, whose ruling it is whether one read deep is the rule (task #11499, a decision gate).

The family "a picker leaving an arm over a shape" walks it: its walk counts the boxes no demand of the session needed (14 over 358 sessions on 2026-12-08) and asserts nothing about them, and the work checks are stated for a branch one read deep. If the ruling is that the rule reaches deeper and the core is changed, change that family's `Design` to `Plain` and require the count to stay zero.

**The work bound and how a decision is counted.** The work checks bound paths resolved, which a re-check that confirms an entry does not move, so they do not depend on whether deciding that an inherited entry needs no re-check counts as work. The crate does count it (`Counters::index_entries_touched`: each reader looked at to decide, each re-check, each entry passed over). On the steps the gate judges, the core touched up to 11 index entries where the bound was 3 paths, and probed the store up to 17 times where it was 5 (each walk prints its own). That is a constant at this size; whether it grows with a design's size is G1's question, tested at N = 100, 1,000 and 10,000 in `tests/eval_core/inheritance.rs` and open in task #10926.

## Not covered

- **Schedules.** One sequence of host calls is one schedule: `Executor::turn` runs every ready body in arrival order, and one resource serialises its sections. Which ready body runs first, which finished section is delivered first, and two resources racing are not varied; nothing builds the seam for it, and the gate for "everything demanded is eventually answered or reported" (task #10948) carries that choice.
- **Results that are not deterministic** (#10571). Every family's kinds claim determinism, so no walk files a result with a nonce; for one that is not, the property reads "given the same non-deterministic results", and the check would need a seeded oracle, as the random-sequence test's check 2 has. The debug mode's re-run of determinism claims (`Builder::rerun_claims`) is not set on the walks' cores, so no walk reaches it, nor `hand_over`'s offer of a section to a re-run; `tests/eval_core/debug_mode.rs` checks them. Nor does any walk reach what Leo's ruling of esc-10571-3 added: the report of a determinism claim that the result already held at its key shows false (`finish::filed`, `ClaimFailure::OtherContentThanHeld`), told with the debug mode off too, or the demotion of a view-opener whose trials took a result not claimed deterministic (`recorder::answered`, `Entry::claim`). The walks' kinds claim determinism truly and none is not deterministic, so neither can fire there; `tests/eval_core/determinism.rs` checks both, and the sequences G0 reaches the demotion (`SeededNondeterministicSolve`).
- **What is not built**: what was there last time (#10572); trimming the store (#10573); pending and intermediate answers (#10574); priorities and the time budget (#10575).
- **What a join leaves on a snapshot the host let go of** (#10570). The walks reach joins and count them: "a run in flight joined" is required in the three measure walks, and the never-join variant under "Shown to fail" leaves it at zero, every answer right; what a joiner is told is judged as every other answer is. No walk lets go of a snapshot while a join keeps its index (see the driver's account above), so none reaches `prune` keeping an index for the work a live request waits on, or for a node `break_rings` started again on a snapshot nobody holds, or a run on a snapshot nobody holds dropped at its request as its joiner leaves it there (the `Ask::Read` arm of `advance`). The node started again needs a ring through joins in both directions, closed by a read made after both joins; no test builds one (#10570's review amendment "prune honours what break_rings keeps" says why). `joining::a_lookup_joins_a_run_on_a_snapshot_the_host_let_go_of_whose_index_is_released_once_the_wait_ends` checks the first, and `joining::a_run_on_a_snapshot_the_host_let_go_of_is_dropped_at_the_request_its_joined_lookup_leaves_it_at` the second; `joining::a_run_whose_last_joiner_leaves_at_its_request_is_dropped_there` checks that drop on a snapshot the host holds.
- `Event::Progress` is never judged; when a section's note arrives depends on its thread.
- A snapshot edited from one never asked on, and a second snapshot made whole by `Core::snapshot`: every snapshot the walk makes is asked on in the move that makes it, and only the first is made whole.
- **Work**: reader-first more than one read deep (the finding above), and by anything but the side of a box; the work checks outside plain families, for a source that was unfinished, and for a step not run straight to rest; when a budget must end a request, beyond a session's first request; which answers a budget-ended request was told first; growth with a design's size (G1). Which bodies run and whether any runs twice: the skill `eval-core-no-extra-work`.
- **A core built on another core's store**, and a stored result found at another place: the store-validity walk (`.claude/skills/eval-core-store-validity/SKILL.md`).
- **The dependence flag** beyond one probe in a snapshot (a probe read through another probe's view, an opener that defers), and its exactness beyond what the reference interpreter defines. Leo's ruling of 2026-12-08 in task #10893 ("Given"; contract Part C, "One rule for every view") made the rule the core follows for a view inside a view the contract's own (section 6, last bullet), and left the requirement that a view supposes only places that read its opener as a duty on kinds. The reference follows that rule, and the core's rule for children a running body declares, so the walk cannot witness a fault in either: `tests/eval_core/nested_views.rs` pins the first, three levels of view included, and no task builds an oracle that shares no rule with the core.
- Sessions longer than the bounds, designs outside the families, more requests live or snapshots made than each alphabet allows.
- The instance layer (`crates/reify-eval-instances`) and everything above it; its integration gate is task #10665.
