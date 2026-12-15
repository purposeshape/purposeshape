---
name: eval-core-no-extra-work
description: "Check a change to how the new evaluation core (crates/reify-eval-core) decides which bodies run against its promise that no work is done that a fresh evaluation would not do, and none twice. Use when a change touches src/in_progress.rs, finish.rs, store.rs, lookup.rs, key.rs, recipe.rs, kept.rs, or follow, join_or_miss, miss, start, found, step_lookup, step_check, reply_to_body, release_joined, remove_reader, the Ask::Read arm of advance, awaited_work, needed, drop_work_not_awaited, drop_work_if_unwanted, end, replace_demand, release, charge_resolution, close or break_rings of executor.rs, or Walk::decide of confirm.rs, or tests/eval_core/snapshot_function/runs.rs, fresh.rs or tests/eval_core/logged.rs; when a run check (R0 to R7) of the snapshot_function walk fails; or when asked whether an edit can cost work in proportion to the design, whether the same computation can run twice, or whether work goes on for a request that has ended. NOT for: a wrong or stale answer (use eval-core-snapshot-function), a stored result found where it should not be (use eval-core-store-validity), a trial that is not the truth about the supposed design (use eval-core-trial-truth), growth of work with a design's size, the order ready bodies run in, the old engine (crates/reify-eval), or the instance layer."
---

# No work is done that a fresh evaluation would not do, and none twice (the evaluation core)

**The property.** For every sequence of host events: no body runs that a fresh evaluation of a demand some live request held would not run, and no computation's body runs twice where the contract says one waits for the other. (Catalogue statement T9; contract 4.1, 4.4, 10, 11 G1 to G3.)

**The harm when it breaks.** No answer is wrong. An edit costs work in proportion to the design and not to the change, which is what a user holding a slider feels. An engine that recomputed everything would pass every other check of this crate.

The check is not a model and not a proof. It is a set of rules about which bodies ran, R0 to R7, judged inside the sessions of the bounded exhaustive walk that the skill `eval-core-snapshot-function` describes (`crates/reify-eval-core/tests/eval_core/snapshot_function/`): every sequence of a host's moves up to a length, on a few small hand-built designs, each on a real core. That walk can be exhaustive because `Executor::turn` runs every ready body on the calling thread and a finished section is delivered only by `wait` or `drain`. A pass covers the designs, moves and bounds of those walks and nothing else. No verifier that runs on Rust is installed on this host.

**Read the other skill first for the walk itself:** what a family, a move, an alphabet, a session and the closing probe are, and how a printed session reads. In one line each: a *family* is one small design with its edits and the demands a host may ask for; a *move* is one host call (open a request, take a turn, wait for a section, run to rest, end or replace a request, forget a snapshot); a *session* is a sequence of moves on one core; a *walk* plays every session up to a length, drawing moves from an *alphabet*; the *closing probe* runs the core to rest after the moves and asks for every compared path again. The *gate* walks run in every merge's tests; the *wider* walks are the same walks a move longer and run in the offline deep-test lane after merges. This skill says what the run checks add. Three things the contract does not state as such are asserted here as consequences the model-checking catalogue draws: "a key's body completes once", "every tick of a drag inherits", and the two-sided "work kept equals what live requests wait on".

## Run it

```
export CARGO_HOME=/tmp/reify-agent-cargo-home RUSTC_WRAPPER=sccache CARGO_INCREMENTAL=0
cargo test -p reify-eval-core --test eval_core snapshot_function -- --nocapture
```

The first line is the verify environment of `dark-factory-orchestrator.yaml` (`verify_env`): in a warm worktree a bare `cargo` recompiles every dependency.

One command runs both skills' checks: 36 walks, 62,842 sessions, 265,741 moves, 709,439 answers compared (2026-12-14). Over them R1 and R2 are judged once a session in 53,338 sessions, R3 on 207,324 steps, R4 on 13,227 sessions, R5 559,776 times, R6 on 7,261 sessions, R7 on 67 pairs of steps, R0 on 311 held demands. After the build, in the dev profile, a passing run took 399 CPU-seconds and 217 s on 32 cores at a load average of about 110 to 140 (2026-12-14); with 26 walks it had taken 360 CPU-seconds and 189 s at a load average of 120 to 146 (2026-12-10). What the run checks add to that is under "What the run checks cost".

A passing run ends `test result: ok. 133 passed; 0 failed; 41 ignored`. Thirty-six of the tests that passed are the walks, each printing one line that begins with its family's name and `sessions:`; the others are unit tests of the check. The 41 ignored are the wider walks. On a loaded host it takes 3 to 10 minutes of wall time, so run it in the background or with a long timeout, to a log file.

`--nocapture` prints, after each walk's counts, a line "the run checks:" with how many times each rule was judged and how many times it failed where the family only counts it, and for those the first session and fault. A walk whose runs are judged less far than its longest sessions says so in its line: "(the runs judged up to 4 moves of 5)".

The wider walks (`snapshot_function_wider.rs`, 41 tests, `#[ignore]`d) judge the same rules one move longer. The offline deep-test lane runs them in release after merges; by hand:

```
cargo test --release -p reify-eval-core --test eval_core snapshot_function_wider -- --ignored --nocapture
```

Run a family's wider test before landing a change to its data, and every wider test before landing a change to a rule: the gate does not run them, and the offline lane would meet a failure after the merge. A declaration a family lacks can show only one move past the gate (it did, for the solved part of "a solve beside a cell an edit leaves as it was").

## What the run checks cost, and where they stop short

The merge gate gives each test under `snapshot_function::gate::` 1,800 s, and the offline lane gives each wider walk 2,160 s (`.config/nextest.toml`). On a loaded host the slowest walks have little margin under those ceilings, and a ceiling is never raised: a walk is shortened or split (DA6 of `docs/prds/offline-deep-test-lane.md`, the normative copy of that argument). So the run checks are held to one rule: **they may not make a test the slowest of its tier.**

Measured on 2026-12-10 with main's test binary and this check's side by side, each walk alone in its own process, at a load average of 160 to 285: the run checks cost a walk between 1.07 and 1.9 times its CPU, 1.4 at the median. The eighteen gate walks main has took 279 CPU-seconds without them and 379 with; the eight walks of the six new families add 34, the largest 11.

A walk can therefore judge the runs one move short of its longest sessions (`GateWalk::runs_judged_one_move_shorter`, `gate_walk.rs`): the longer sessions are played on cores whose runs are not logged, and only the checks of `eval-core-snapshot-function` judge them. `one_longer` lengthens both lengths. A walk split into parts by `GateWalk::opening` keeps how far its runs are judged: each part's setup is one move longer, and its runs are judged one move less far after it. Five walks use it, three for cost and two for a finding:

| Walk | Longest | Runs judged to | Why |
|---|---|---|---|
| gate: two cells, one reading the other, chain | 5 | 4 | the slowest gate walk: 64 CPU-seconds on main against 79 with the runs judged throughout; as built, 67 against 72 in a second measurement. Its wider twin judges the runs to 5 moves of 6 |
| wider: two cells, one reading the other, requests | 5 | 4 | the slowest wider walk: 87 against 133 throughout; as built, 100 against 107. Since task 11648, walked in parts by the demand its first move opens, four tests, each part judging the runs to the same depth |
| wider: two cells apart, budgets | 4 | 3 | 67 against 100 throughout; as built, 75 against 79. Since task 11648, walked in parts by the demand its first move opens, three tests, each part judging the runs to the same depth |
| wider: a measure over a shape, chain | 7 | 6 | finding F4 fails R2 at seven moves |
| wider: a picker beside a held shape, after a held edit | 5 after its setup | 4 | finding F5 fails R6 at five |

The last two are wider walks that task #11502 made two moves longer than their gate walks. At one move longer than the gate every rule holds on every family. What stays unjudged is under "Not covered".

To time a walk: build once (`cargo test -p reify-eval-core --test eval_core --no-run`, with `--release` for a wider one), then run the test binary it names under `/usr/bin/time -f '%e %U %S'` with `--exact <test name> --nocapture` (and `--ignored` for a wider one), and compare with the slowest test of its tier run the same way at the same time. CPU seconds on this host vary by a tenth or more with its load.

## What a test can see of which bodies ran

Nothing under `src/` was changed for this check, and nothing in it reaches the core's internals.

| What | How |
|---|---|
| bodies started, per kind | `Counters::body_runs`, counted where a lookup missed and a body starts |
| results filed, per kind | `toy::Filed::in_store`: `Core::selected_store` with a `keep` that counts and keeps nothing. A body that opened no view files one result at the end of its chain of reads; one that read through a view files after its record. The first result filed at a key stays and the store is never trimmed, so on a core that began on an empty store this is the number of distinct computations completed and filed |
| runs completed, alive and dropped, per kind | `tests/eval_core/logged.rs`: the session's core registers every toy kind and the probe wrapped as `Logged<K>`, which notes each run's first poll, its completion, and its drop where it is dropped first, in a thread-local log. It makes no call on the body's context, so no key changes. `dropped` is started less completed less alive, which counts a body dropped before its first poll. Any other core a test builds on that thread (the oracle's) registers the plain kinds |
| sections started; boxes made, by side | `Counters::sections`; `toy::Watch::sides_in_order` |

**A computation** is a kind and, request by request, what its body read: each binding's name and steps (or a child's step and declaration) with the content it gave. The path, the snapshot, the node's own declaration and which place a binding resolved to are not in a key. So `cell[a]` and `cell[c]` are one computation whenever `a` and `c` are equal, at two paths or on two snapshots.

**The oracle** (`snapshot_function/fresh.rs`). `Held` is the list of (a snapshot's inputs, a demand) that some request held over a `Turn`, a `Wait` or a `Run` before the rest that opens the closing probe (`Driver::held_demands`); bodies start only inside those calls and `Drain`. `Fresh::cold(Held)` is a cold core, with plain kinds and a kernel of its own, that answers each pair in turn on a snapshot made whole, runs to rest and ends the request: what it files per kind is "what fresh evaluations of the held demands file". `Fresh::on_store(copy, Held)` does the same on a copy of the session's store, and ends with the cold count plus one for each result the session filed that no fresh evaluation of a held demand files. The copy leaves out shapes, whose boxes live in the session core's kernel.

Three limits of that oracle:
- It is the same core. A fault that makes a fresh evaluation itself do extra work is in it too. Rule R0 calibrates one cold evaluation against the reference interpreter of `tests/eval_core/sequences/`, which shares no code with the core, on the families without a view. For a solve the only oracle that does not share the core's code is rule R7's hand-stated number.
- It compares over a whole session, not over time.
- It cannot see an unneeded result whose key a needed one has. A family's inputs are chosen so that the result it exists to catch has a key of its own.

## The rules

Code: `snapshot_function/runs.rs`, each rule a function of the numbers it compares, with a unit test beside it. `C` is the session's core; "at the rest" is the rest that opens the closing probe; "a cause" is a move that takes demand away, or a budget doing so (`End`, `Replace`, `Forget`, a request the core ended for its budget). Each family says which rules are asserted on it (`family.rs`); a rule it does not assert is counted, and its failures and first failing session are printed.

- **R0, a fresh evaluation runs a body for each node the reference works out, one per computation.** For each held demand, on a cold core: results filed per kind equal the nodes of that kind the reference answers, less the further members of a one-computation group; and bodies started equal results filed.
- **R1, nothing is filed that no fresh evaluation of a held demand files.** At the rest, per kind but shapes: the oracle on a copy of the session's store files what the cold oracle files. In a session with no cause whose filed counts already equal the cold oracle's, that follows and the second core is not built.
- **R2, every body that completes files a result of its own.** At the rest, per kind: completed equals filed. A computation run a second time files nothing new.
- **R3, no run is lost while the host has taken no demand away.** After each step, until the session's first cause: nothing dropped.
- **R4, exactly the bodies fresh evaluations need, each once.** In a session with no cause, at the rest: started, completed and filed are equal per kind, and filed equals what the cold oracle files, shapes included.
- **R5, nothing wanted, nothing done.** The core is quiet when every live request has been told all it demands and no confirmation can be going: each live request's snapshot did not inherit, or has reached an idle rest since. After a step that leaves it quiet, no body is alive. Over a `Turn`, `Wait` or `Run` entered quiet, no body starts, no section starts, no path is resolved and the store is not probed. The second condition is there because the core keeps the entry a live snapshot's confirmation is working on whether or not a request wants it (`Executor::needed`).
- **R6, a box is made once per stretch of need** (plain designs). A stretch of need of a side opens at a turn during which a live request needs a box of that side, and closes at the first step after which no live request that held its demand at the session's last turn still needs it. Boxes of a side made are at most the stretches opened. The wording is this narrow because of finding Q3 below.
- **R7, a solve runs as often as its family says.** The family states, per edit, how many solve bodies start when the solve is asked again on a snapshot that edit made; an `Open` from a settled core followed at once by `Run` starts exactly that many, whether the new snapshot inherits or goes through the store.

**One computation, and when both may run.** A family declares the sets of paths that are one computation in every snapshot it can reach (`family.rs`, `OneComputation`). Most are *joining*: the second lookup waits for the first run, and one body runs. Some *may run together*; their kind is exempt from the per-kind clauses of R0, R2 and R4 in that family, and its duplicate completions are counted as "ran together":
- *twins*: one reads the other. Asked for the reader first on an empty store, both run (contract 10: "unless that run is waiting on it").
- *passers*: their equal reads are answered at different times, so one's lookup follows the other's outstanding request, is answered first and gets ahead of it. The contract does not ask a lookup to wait for a run whose reads so far are fewer than its own. A node is a passer with itself on a second snapshot in flight, which a group of one path says.
- the finding F3 below, until it is ruled.

The rules never bound starts by "one per computation" in a session with a cause: a body dropped because its demand went and wanted again runs again from the start (contract 10), and the run log cannot name a dropped run's computation.

## Families, and what each is judged for

Each family is one design (`families.rs`) with what it says of its work (`family.rs`): its one-computation groups, the rules asserted on it, and, with a solve, R7's number per edit. "Exempt" is the kind of a group that may run together. The first eighteen are the families of `eval-core-snapshot-function`, whose table has their designs and what else they are for; the last six were added for this property.

| Family | One computation | Asserted | Counted, and why |
|---|---|---|---|
| two cells, one reading the other | `[y]` with itself on a second snapshot: the finding F3 below (#11607). Exempt: cell | R0 to R5 | cells' duplicate completions: 49 of the 1,906 sessions its chain walk judges the runs of (328 of all 11,410), REQUIRED above zero |
| two cells apart | none | R0 to R5 | |
| a reader deferred behind an earlier read | `[q0, q]`, twins. Exempt: cell | R0 to R5 | no demand asks the reader first, so the twins never both run here |
| a cell an edit leaves as it was | none | R0 to R5 | |
| a measure over a shape | none | R0 to R6 | |
| a picker leaving a costly arm | `[r, ri]`, passers. Exempt: cell | R0 to R6 | cells' duplicate completions |
| a picker beside a held shape | `[sc, sc2]`, twins. Exempt: cell | R0 to R6 | |
| a picker leaving an arm over a shape | none | R0, R2, R3, R5 | R4's last equality and R6: the known gap, reader-first one read deep (#11515). Its walk REQUIRES both to fail at least once (12 and 13 sessions). R1 cannot see it: the extra result is a shape |
| a cell past a depth setting | `[q, g/t]`, twins at depth 3. Exempt: cell | R0 to R5 | |
| a call declaring its child | none | R1, R5 | R0, R2, R3, R4: a call is dropped as it declares the child its last waiter waits through, and runs again when wanted (contract 10) |
| a solve, its solved part, and a probe | `[t]` with itself on a second snapshot, passers. Exempt: the solved part | R1 to R5, R7 (`k := -2` → 1 solve body, `u := 1` → 0) | R0: the reference works every path of a trial out afresh, the core shares what did not depend |
| a ring that an input opens | none | R1, R5 | R0, R2, R3, R4: a ring's bodies are discarded, and breaking a ring through a lookup starts bodies again (F1 below) |
| a call past a children setting, and its reader | none | R1, R5 | R0 on all 12 held demands it judged, R2 and R4 in 1 session each: not read |
| a call reading another call's child | none | R1, R5 | R0 on 8 held demands, R3 on 544 steps, R4 in 104 sessions: asked `[r]`, a cold core starts two call bodies, files one and drops the other, a call dropped as it declares the child its last waiter waits through (contract 10), as in "a call declaring its child" |
| a grandchild under a call declaring its child only when on | none | R1, R5 | |
| a member reading through its scope's binding | none | R0 to R5 | |
| a solve whose trials read a member past a depth setting | none | R1, R5 | R0 on all 12 held demands it judged: the reference works every path of a trial out afresh, as in "a solve, its solved part, and a probe". R2 and R4 in 2 sessions each: not read |
| two solves on a ring while g is present | none | R1, R5 | R0 on all 12 held demands it judged: the reference works every path of a trial out afresh, as in "a solve, its solved part, and a probe". R3 on 1,370 steps, R4 in 256 sessions: not read; their first failing sessions are on snapshot 1, where g is absent and the solves are no ring |
| two shapes of one side | `[s1, s2]`, joining | R0 to R6 | |
| a sibling no demand reaches | none | R0 to R5 | |
| twins asked reader first | `[q0, q]`, twins. Exempt: cell | R0 to R5 | cells' duplicate completions: 116 sessions, REQUIRED above zero |
| a solve beside a cell an edit leaves as it was | `[t]` with itself on a second snapshot, passers. Exempt: the solved part | R1, R2, R3, R5, R7 (`a := 2` → 0, `k := -2` → 1, `u := 1` → 0) | R0, as for every design with a view; R4 (never failed). The solved part's duplicate completions: none in its gate walk, 8 sessions one move longer |
| two instances of one solve | the instances, their solves, their solved parts, their constraints: four joining groups | R1, R2, R3, R5 | R0; R4 (never failed) |
| a trial that makes a box | none | R1, R2, R3, R5 | R0; R4 (never failed). R6 is not judged on a design with a view |

The six new designs:

| Family | Design | Walked as | What it is for |
|---|---|---|---|
| two shapes of one side | `s1 = shape(side)`, `s2 = shape(side)`; edits `side := 2`, `u := 1` | chain with turns and waits, 3 moves (409 sessions); requests, 3 moves after `open [s1]; turn` (1,702) | the same computation not run twice at once: two lookups stepped in one turn; a second lookup while the box is being made, on the same snapshot and on an edit that changes nothing read; a request ended while another's lookup is joined to its run |
| a sibling no demand reaches | `x = cell[a]`, `y = cell[x, b]`, `z = cell[c]`, with no value of `c` equal to a value of `a` | chain over `[y]`, `[z]`, 3 moves after `open [y]; run` (386) | no body for a node no demand reaches: after `open [z] on a := 2`, x is not worked out for `a = 2` |
| twins asked reader first | `q0 = cell[k]`, `q = cell[q0]` | chain, 3 moves (187) | the exemption shown: `open [q]; run` completes two cell bodies and files one result; `open [q0]; run; open [q]` completes one |
| a solve beside a cell an edit leaves as it was | `s = solve(t; c)`, `t = solved_int(s)`, `g = cell[a] / ten`, `c = cell[t, g, k]` | chain, 3 moves after `open [s]; run` (386) | a solve is not run again where every member answers as recorded (`a := 2`: g is worked out again and answers as before), by inheriting and through the store; it runs once where one differs |
| two instances of one solve | `i0`, `i1` scopes of `{ s = solve(t; c0), t = solved_int(s), c0 = cell[t, off] }` | chain, 3 moves after `open [i0/t]; run` (224); requests, 3 moves (349) | at a key holding records of which none applies, the second instance's lookup joins the first's run: `open [i0/t]; run; end request 1; open [i0/t, i1/t] on off := -4; run` |
| a trial that makes a box | `w = solved_int(s)`, `s = solve(w; c)`, `c = cell[w, m]`, `m = measure(b)`, `b = shape(side)` | chain with turns, waits and ends, 3 moves after `open [w]; turn` (140) | a lookup in the snapshot joins a run under a trial (`open [b]; turn`: one shape body for both) |

New counts a walk's gate test may require (`reached.rs`), beside the older ones: an exact session, and one over two snapshots (R4 judged with something filed); one run for two demands, on two snapshots, with one under a trial; a filed result found again without inheriting; a run dropped for a cause, and one where another run was kept; a turn entered quiet, and one with sections still running; ran together; a solve not run again beside a cell that ran; a solve joined at failed records; a tick whose source itself inherited. Each gate test lists those its walk must reach, and a unit test beside each new walk says which named sessions the walk enumerates. The walks of the first eighteen families are in `gate.rs`, those of the six new families in `gate_runs.rs`, and what both share (`GateWalk`) in `gate_walk.rs`. The two-shapes walks and the joined measure walk also require the older count "a run in flight joined".

## Coverage record

Last confirmed on 2026-12-15 against the code of `task/10576` at its commit "feat(reify-eval-core): a view-opener's reads end with the members its trials rested on (task 10576, step-8)", the branch's last commit to change the crate's source, which lands on main with #10576 (#10576's sync commit, `git log -1 --format=%H --grep='^Merge task/10576 into main' main`, which prints nothing until the merge is on main). The walks were run on the tree of the branch's later commit "test(reify-eval-core): the snapshot-function walks judge P9, what an answer read (task 10576, step-14)", whose source is the same: every gate walk passed with its required counts above zero, in the run of `snapshot_function` (133 tests), and every count line of main `ddba7184dc`, #10576's base, was there again, line for line. #10576 (leaf υ, what an answer read and what read it; PRD 5.2, 12.2) changed in the covered files: the host calls `Core::reads` and `Core::readers` (`host.rs`, with `Executor::reads` and `readers`), which only read a snapshot's index, so run no body and move no counter, and which the walks call at each step (P9); `Walk::decide`, whose test of a kept reader that declared the entry, for `Decision::RecheckDeclaredBy`, now calls `Entry::declared_child` in `index.rs` with the same predicate, so its reader order, its frontier and when it defers are unchanged; `finish::filed`, which puts the members of a view-opener's record, as the places they are at, beside its outside set (`rested_on::Trials`), filing nothing more and nowhere else; and `Lookup::found`, which keeps them for an opener found by its record (`Check::trials`). Three rows of "Shown to fail" name functions #10576 changed, and each was applied again at that tree, built into a test binary of its own, and failed as its row says: `finish::filed` not filing a result that depended on a trial (five walks, R2: `open [s]; run` completes 2 cell bodies and files none); `Walk::decide` never deferring (two walks, by the older checks: P8 on the costly-arm chain, 4 paths resolved where the change accounts for 3, and P7 on the held-shape walk, a box of side 6 no demand needs); and `Recording::finish` checking a record's members in reverse order (the two named tests of `rested_on` and `rested_on_check`).

Before that, last confirmed on 2026-12-14 against the code of `task/10572` at its commit "amend: what a run is handed from last time has one shape, index::LastResult, from Indexes::previous to finish::content_and_state (task 10572)", the branch's last commit to change the crate's source, which lands on main with #10572 (#10572's sync commit). The walks were run, in one run of the whole crate's tests (841 passed, none failed), on the tree of the branch's next commit, "amend: the tests of what was there last time share one told and one not_deterministic, in warm.rs; q_c12's messages say what each column shows (task 10572)", whose source is the same; its test bed gains two host-side helpers in `tests/eval_core/warm.rs`, `told` and `not_deterministic`, which no walk calls, and changes beside them only `previous.rs`, `previous_questions.rs` and the head of `main.rs`: every gate walk passed with its required counts above zero, in the run of `snapshot_function` (116 tests). That review amendment changed no behaviour. `LastResult`, what a run is handed from last time, moved from `task.rs` to `index.rs`, where it holds the `Given` (the outcome and the state kept beside it) and the content, and `LastAnswer` holds it beside what the answer read. In the covered files only `finish::content_and_state` changed, in how it reaches the outcome it compares and the state it carries. No row of "Shown to fail" names it, so none was re-applied.

Before that, last confirmed on 2026-12-14 against the code of `task/10572` at its commit "feat(reify-eval-core): a run returning its handed result with no keep carries the handed state (step-20)", the branch's last commit to change the crate's source before that record. The walks were run on the tree of the branch's later commit "docs(evaluation-core): contract text for Leo's ruling of esc-10572-4 (step-22)", whose source and test bed are the same but for `tests/eval_core/previous_questions.rs`: every gate walk passed with its required counts above zero, in the run of `snapshot_function` (116 tests). After the record below, #10572 carried out Leo's ruling of esc-10572-4 (2026-12-13) and changed in the covered files: `Executor::start` asks for what last time gave the run's path with the run's key, and a run under a view is handed nothing; `finish::filed` keeps beside a result the run returned again the state the run was handed where it kept none (`finish::content_and_state`, which replaces `content_of`). The diff from that record's commit also holds main's #11548 (a held thing is refused on a resource outside its reach), merged in by the branch's commit "Merge main into task/10572": in the covered files it changed `Executor::add_resource` (it takes the resource's reach), `Core::add_resource`, the new `Core::add_resource_in`, and the docs of `Core::into_store` and `Core::selected_store`, none of them a function a row of "Shown to fail" breaks. Three rows of "Shown to fail" name the ruling's two functions, and each was applied again and failed, each built into a test binary of its own: `Executor::start` standing a run at its recipe's key (fourteen walks, R2, as its row says); `Executor::start` not standing a run, applied as the `stands` call removed (nineteen walks, seventeen by R2 and the two two-shapes walks by R0: the row's eighteen and the joined measure walk, which the note above the table says fails under most variants; and the unit test `sessions::tests::a_walk_whose_runs_are_judged_one_move_shorter_judges_them_in_the_shorter_walk_s_sessions`); `finish::filed` not filing a result that depended on a trial (five walks, R2, as its row says).

Before that, last confirmed on 2026-12-12 against the code of `task/10572` at its commit "docs(evaluation-core): leaf π's proposed text for Q-C12 and Q-C13, and what it decided where the text was silent (#10572 step-14)", the branch's last code-bearing commit before that record: every gate walk passed with its required counts above zero, in the run of `snapshot_function` (111 tests). Nothing in the covered files changed on main between #10571's merge and #10572's base. #10572 (what was there last time, contract 5.7) changed in the covered files: `Executor::start` passes the path's pointer to the run, and `Executor::finish` the claim a run stands by (`finish::stood_by`); `finish::filed` files the state kept beside a result and gives a result returned again the content `previous`'s answer had; `StoredResult` gains that state, which `Lookup::found` carries into its entry. Three rows of "Shown to fail" name functions #10572 changed, and each was applied again at this commit and failed as its row says: `Executor::start` standing a run at its recipe's key (fourteen walks, R2); `Executor::start` not standing a run, applied as the `stands` call removed (eighteen walks by R2 and the two two-shapes walks by R0); `finish::filed` not filing a result that depended on a trial (five walks, R2).

Before that, last confirmed on 2026-12-10 against the code of `task/10571` at its commit "Merge main into task/10571 (the no-extra-work check and #10657)", which lands on main with #10571 (#10571's sync commit): every gate walk passed with its required counts above zero; the wider walks were not run there. Of the covered files, #10571 changed `finish::filed`, `Store::file` and `file_rested_on` (the result kept at a key is the answer, at most one result per key is live, and a run's own result is dropped where one is held), `Content::of_produced` (a nonce in the content of a result not claimed deterministic and not hashed by value), `Lookup::found` (the found result's claim), `counters.rs` (two re-run counters), the doc of `Core::selected_store`, and in `executor.rs` `start` (a sampled run records its transcript), the call sites of `found` and the re-run calls of `finish` and `hand_over`. A re-run is not a body run: it moves no counter but the two re-run counters, and the walks' cores set no `rerun_claims`. The `finish::filed` row of "Shown to fail" was applied again there and caught by the same five walks, R2 ("1 toy.cell bodies completed and 0 toy.cell results are filed"). A task branch is rebased before it lands, so the record names the sync commit by its merge: `git log -1 --format=%H --grep='^Merge task/10572 into main' main`. That probe prints nothing until the merge is on main.

Before #10571 it was last confirmed on 2026-12-10 against the crate source of main `38ce7ee4b6`, which this check's branch merged: every gate walk passed with its required counts above zero, and every wider walk passed. The variants under "Shown to fail" were applied on 2026-12-09 to the source of main `6f91c76bf2`, from which `38ce7ee4b6` differs only in a doc comment of `host.rs`, and eight of them again on 2026-12-10 on the merged tree. A task branch is rebased before it lands, so the record names the sync commit by its merge: `git log -1 --format=%H --grep='^Merge task/t9-no-extra-work-check into main' main`. That probe prints nothing until the merge is on main; where it prints nothing, this check is not on your main yet, and `38ce7ee4b6` stands in for the sync commit.

The run checks describe these, in `crates/reify-eval-core/src/`:

| File | What |
|---|---|
| `in_progress.rs` | `InProgress`: `stands`, `asks`, `ended`, `asked`, `joinable`, `join`, `left`: where a run stands, which lookups follow or join it, and when they are released |
| `executor.rs` | `look_up`, `step_lookup`, `follow` (a filed request, then one a run in flight made, then a standing run), `join_or_miss`, `miss`, `start` (where bodies are counted), `found`, `step_check`, `reply_to_body`, `release_joined`, `remove_reader`, the `Ask::Read` arm of `advance`; `needed`, `awaited_work`, `drop_unwanted_work`, `drop_work_not_awaited`, `drop_work_if_unwanted`, `end`, `replace_demand`, `release`, `charge_resolution`, `prune`; `break_rings` |
| `finish.rs`, `store.rs` | `finish::filed` (what a finished body files, and where; since #10576 it keeps a view-opener's members beside its outside set, which files nothing more); `Store::file`, `file_rested_on`, `probe`, `selected` |
| `key.rs`, `recipe.rs`, `lookup.rs`, `content.rs` | what enters a key, so what makes two nodes one computation |
| `kept.rs`, `confirm.rs` | `kept::take_over` (what a new snapshot keeps of its source's demand); `Walk::decide` (reader-first; a kept reader that declared the entry, by `Entry::declared_child` in `index.rs` since #10576) |
| `counters.rs`, `host.rs` | `body_runs`, `sections`; `Core::selected_store`; `Core::reads` and `readers` (since #10576), host queries that only read a snapshot's index, so run no body and move no counter; the walks call them at each step (P9 of `eval-core-snapshot-function`) and judge the runs around them |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/10576 into main' main)" -- crates/reify-eval-core/src/{in_progress,executor,finish,store,key,recipe,lookup,content,kept,confirm,counters,host}.rs
```

If it prints anything, read the diff against this record before trusting a pass. Move the sync commit forward only after you have confirmed, at the new commit, that the walks still reach the code that changed: the gate passes, each walk's required counts are above zero, and for a change to a rule the variant for that rule under "Shown to fail" still fails. `/maintain-formal-verification-skill` does that as a pass of its own; it is a user-level skill, not in this repository, and without it the three checks of the sentence before are the procedure.

`executor.rs`, `kept.rs`, `confirm.rs`, `store.rs`, `finish.rs`, `key.rs`, `lookup.rs`, `counters.rs` and `host.rs` are also in the coverage records of `eval-core-snapshot-function` or `eval-core-store-validity`. For a change to one of them, follow each skill that lists it.

## Shown to fail

Each of these was applied to the crate's source as a scratch change, the gate was run against it, and the change was dropped, on 2026-12-09 with the crate source of main `6f91c76bf2` and the tests of this check at commit `75d5373d2c`. There are 38 variants, each a small edit that breaks one rule; all but two change work and no answer. The gate catches 26. Where several walks catch a variant, the one named is the first to fail in the order the walks then had in `gate.rs`, and the count is of all that failed then. A walk stops at its first failing session, so the session printed is one of the shortest that shows the break, not always the one the family was designed around.

The tests changed in three ways after that run, and the table's counts of walks are as they were before: the merge of main added the joined measure walk (#11503), which fails too under most variants; the two-cells chain walk judges the runs up to four moves, and in every variant it caught, its failing session has two or three moves or it failed by a required count; and "a solve beside a cell an edit leaves as it was" declares `[t]`. Eight variants were applied again on the merged tree on 2026-12-10, and each is caught by the same rule as in its row: `joinable` never finding a run (21 walks: R2 in 20, R0 in the two-shapes chain); `step_check` missing where no record applies (R2 on solves in the same four walks); joined lookups waiting until the run ends (the same five walks, "ran together" at zero on the two-cells chain among them); `take_over` keeping what only the source's demand needed (R1 in three walks, P8 in four); `drop_work_not_awaited` dropping nothing (25 walks: R5 in 24, R1 in one); a budget's end skipping its drop pass (the budgets walk, R5); a join adding no wait (R6 in five walks); a record resting on inputs read only by a node that did not depend (R7, the one walk). The two variants nothing caught on 2026-12-09 were applied again on 2026-12-10 to the source of main `4347062fe5`, with the tests of task #11670, and each new test failed by its assertion.

**Joining: the same computation is not run twice at once**

| Broken variant | Caught by |
|---|---|
| `InProgress::joinable` never finds a run | twenty walks, R2: `open [x]; open [x] on a := 2; run` completes 2 scope bodies and files 1 (the root scope is one computation on both snapshots). On shapes: two-shapes requests, `open [s1]; turn; open [s2]`, 2 completed and 1 filed; in the two-shapes chain R0 fires first (a cold core asked `[s1, s2]` starts 2 shape bodies and files 1) |
| `joinable` joins only a run on its own snapshot | eighteen walks, R2 on the root scope, by the same session; R2 on shapes in the held-shape walk |
| `joinable` joins only a run in its own state, the snapshot or one view | nineteen walks, R2, by the same session |
| `Executor::start`: a run stands at its recipe's key, not where its lookup missed | fourteen walks, R2: `open [x, y]; open [y] on a := 2; run` completes 3 cell bodies and files 2 |
| `Executor::start`: a run does not stand until it is first polled | eighteen walks, R2 on the root scope; R0 on the two-shapes walks |
| `Executor::reply_to_body`: a run does not stand again after a reply | nineteen walks, R2; R0 in one |
| `Executor::follow`: a lookup does not follow a request a run in flight made | nineteen walks, R2; R0 in one |
| `Executor::remove_reader`: a lookup released at its run's end misses instead of looking again | twenty walks, R2: the root scope 2 and 1; shapes in two-shapes requests, the held-shape walk and the trial walk |
| `Executor::step_check`: where no record applies, a lookup misses instead of joining | four walks, R2 on solves, 3 completed and 2 filed: the solve chain (`open [s]; open [s] on k := -2; open [s] on u := 1; run`), the solve-beside-a-cell chain, and both two-instances walks (`open [i0/t]; open [i0/t, i1/t] on off := -4; run`) |
| `InProgress::asks`: joined lookups wait until the run ends, not until its request | five walks, none by R2 or R4. Four by a required count left at zero: "ran together" on the two-cells and costly-arm chains (the finding F3 and the passers stop happening), "a run dropped for a cause while another was kept" on three. One by R1: the call chain leaves 2 call results where an empty store files 1 |
| `Executor::remove_reader`: joined lookups are not released when their run ends (this one changes an answer) | two walks: R2 on the measure chain (2 measure bodies, 1 result), and the core panics "at rest with no ring of waits left" in the trial walk |

**The store, and what is filed**

| Broken variant | Caught by |
|---|---|
| `Executor::follow` reads a filed result as nothing filed: the engine that recomputes | twenty-two walks, R2: 2 scope bodies completed, 1 filed, by the first session above; R0 in the two-shapes chain |
| `finish::filed` does not file a result that depended on a trial | five walks, R2: `open [s]; run` completes 2 cell bodies and files none |
| `Executor::follow`: a lookup under a view never takes a filed result | five walks, R2: `open [s]; run` completes 3 scope bodies and files 1 |
| `Executor::open_view`: no view-opener's run is recorded | five walks, R2 on solves: 1 completed, none filed |
| `rested_on.rs::Recording::answered`: a record rests on inputs read only by a node that did not depend | one walk, by R7 alone: the solve-beside-a-cell chain, `open [s]; run; open [s] on a := 2; run` starts 1 solve body where the family says none. Every other rule and walk passes it: the second run files a new record, so it completes and files |

**What a new snapshot keeps, and reader-first**

| Broken variant | Caught by |
|---|---|
| `kept::take_over` keeps what only the source's demand needed | six walks. R1 on the sibling chain, `open [y]; run; open [z] on a := 2; run`: 4 cell results on a copy of the session's store against 3 on an empty one; R1 also on the costly-arm and solve chains. P8 of the older checks in three more, the two-cells requests walk first |
| `confirm.rs::Walk::decide` never defers | two walks, by the older checks: P8 on the costly-arm chain, P7 on the held-shape walk (a box of side 6 no demand needs) |
| `confirm.rs::Confirmer::check` never confirms | fourteen walks, P8 |

**Dropping what nothing waits on**

| Broken variant | Caught by |
|---|---|
| `Executor::drop_work_not_awaited` drops nothing | twenty-four walks. R5, a turn entered quiet: `open [x]; end request 1; run` starts 1 body. R5, a body alive: two-shapes requests, `open [s1]; turn; end request 1` leaves a shape body alive. R1 in one walk |
| `Executor::end` skips its drop pass | the same twenty-four walks by the same checks |
| `Executor::replace_demand` skips its drop pass | four walks, R5: `open [x]; replace the demand with []; run` starts 1 body |
| `Executor::charge_resolution`: a budget's end skips its drop pass | the budgets walk, R5: `open [x] with a budget of 0; run` starts 1 body |
| `charge_resolution`: a charged path that no one needs any more is still worked out | the budgets walk, R5, by the same session |

**Keeping what a live request waits on**

| Broken variant | Caught by |
|---|---|
| `Executor::join_or_miss`: a join adds no wait, so the run a lookup joined is dropped when its own request ends | four walks, R6: `open [r]; open [r] on u := 1; turn; end request 1; run` makes 2 boxes of side 2 in one stretch of need (costly-arm chain; both measure walks and two-shapes requests the same with side 1) |
| `Executor::needed` leaves out the entry a confirmation is working on | two walks: R6 on the measure chain (`open [m]; run; open [m] on side := 2; turn; end request 1; run`: 2 boxes of side 2), and the core panics in the ring chain |

**Not caught by the gate, caught by named tests of the crate**, twelve. Each was run against the crate's other tests, the long random and exhaustive ones left out (`sequences`, `store_validity`, `trial_truth`):

| Broken variant | Why no walk sees it | The tests that fail |
|---|---|---|
| the `Ask::Read` arm of `advance` does not drop a run whose last joiner has left | needs a body with two sections and a read between, which the design model has not | `joining::a_run_whose_last_joiner_leaves_at_its_request_is_dropped_there` and two beside it |
| `Executor::prune` keeps every let-go snapshot's index; `prune` ignores the work live requests wait on (changes an answer) | no walk lets a snapshot go while a join keeps its index | `joining::a_lookup_joins_a_run_on_a_snapshot_the_host_let_go_of_whose_index_is_released_once_the_wait_ends`, `joining::a_run_on_a_snapshot_the_host_let_go_of_is_dropped_at_the_request_its_joined_lookup_leaves_it_at` |
| `Recording::finish`: a record's members are checked in reverse order | no family's record has two members read in an order that matters | `rested_on::rests_on_check_stops_at_first_changed_member_in_first_read_order`, `rested_on_check::a_check_stops_at_the_first_changed_member_in_first_read_order_where_an_input_was_read_before_a_node` |
| `kept::inherits` inherits only from a settled source | costs paths and store lookups, not bodies | three tests of `inherited_unfinished` |
| `Executor::follow`: a view-opener's lookup under a trial misses where it should defer | no family has a view inside a view | `nested_views::a_view_opener_that_took_in_nothing_of_an_outer_trial_starts_no_body_under_it`, `nested_views::inner_solve_independent_of_the_outer_trial_runs_once` |
| `Executor::work`: a path released after a budget dropped its waiter is still resolved | inside one turn; the oracle has no budget | `outside::a_reader_dropped_because_a_node_it_reads_has_an_unknown_kind_starts_none_of_its_other_reads` |
| `Executor::take_up_declared` keeps a call whose last waiter was the child it declared | calls are counted, not asserted | `last_waiter::a_body_is_dropped_as_it_declares_the_child_its_last_waiter_waited_through` and six more |
| `Executor::end_outside` skips its drop pass | no family fails outside the inputs | `outside::work_only_a_reader_dropped_for_a_failure_outside_the_inputs_awaited_is_dropped_with_it` |
| `drop_work_not_awaited` discards a body where it should abandon it | changes whether a running section is told it is cancelled, not which bodies run | `sections::a_section_sees_cancelled_when_its_request_is_ended_without_waiting` and five of `ending` and `budgets` |
| `Executor::close` discards a body under a closing view where it should abandon it | changes whether a running section is told it is cancelled, not which bodies run, and no walk reads that: the trial walk reaches Q1's session, where a view closes under a run a lookup joined, and judges only which bodies ran | `joining::closing_a_trial_view_tells_a_section_running_for_a_body_under_it_that_it_is_cancelled`, alone |
| `Executor::awaited_work` leaves out the nodes `break_rings` last started again | rings are counted, not asserted | `cycles::breaking_a_ring_of_three_cells_through_its_lookups_runs_each_cell_s_body_once`, which counts 4 cell bodies where 3 run. `cycles::a_ring_of_100000_cells_answers_cycle_on_the_default_test_thread_stack` does not end under this variant (it did not finish in 900 s where the unbroken core takes 22 s) and was left out of the run |

**Which rules were seen to fail on a broken core.** R0, R1, R2, R5, R6 and R7 were each the first check to fail in some walk, as were the older P7 and P8. R3 and R4 never were: in every walk where either would fail, R2, R0 or R5 fails first. Both fail on hand-built numbers (the unit tests of `runs.rs`), and both fail on the unbroken tree where they are counted: R3 on the ring and call families, R4 on "a picker leaving an arm over a shape", whose walk requires it.

To apply a variant again: make the edit the row names, run the command under "Run it", read the printed rule and session against the row, and `git checkout -- crates/reify-eval-core/src`.

## Reading a failure

A run check prints the rule, the kind and every number it compared, then the session as the walk prints any session. The output is long: `grep -n -A16 'panicked at' <log>` shows each failure with its rule and session, and `grep 'FAILED$' <log>` lists the tests that failed. Steps are numbered through the session's moves and on into the closing probe, so "at step 4" after three moves is the closing probe's run to rest.

**Your change, or a finding already on main?** Run the same command on a clean tree. A finding fails there too, and the gate is green on main: so a rule that fails in the gate only with your change is your change's. The known findings are declared where a gate walk reaches them (F3, on "two cells, one reading the other" only) or lie past the gate's length (F4, F5).

- **R2 or R4, "N bodies completed and fewer results are filed".** A computation ran to its end a second time. Suspect the change if it touched how a lookup finds a filed result or joins a run (`follow`, `join_or_miss`, `InProgress`), or what is filed (`finish::filed`). Suspect the family's data if the session has two paths, or one path on two snapshots in flight together, that read equal contents and are not declared. If the session has two snapshots in flight and two nodes that share the start of their reads, it may be finding F3 on a family that does not declare it: it is, if the same session fails on a clean tree.
- **R1, "on the session's store N, on an empty store fewer".** The session worked something out that no demand it held needs. Suspect what a new snapshot keeps of its source (`kept::take_over`), the confirmation walk bringing up to date what only a departed reader needs (`Walk::decide`), or a drop pass that kept work for an ended request.
- **R3, "a run was lost".** A body was dropped though the host took nothing away. Suspect a drop pass reached from somewhere new, or a join that no longer keeps its run.
- **R5, "work while quiet".** Work went on, or a body stayed alive, with nothing asked. Suspect `end`, `replace_demand` or a budget's end skipping its drop pass.
- **R6, "a box made again in one stretch of need".** A run a live request needed was dropped and started again, or two runs of one shape were in flight.
- **R7.** A solve ran again though every member of its record answers as it did, or did not run though one differs. Check the family's number for that edit against the design first.
- **R0.** A cold core and the reference disagree about how many nodes a demand needs. Check the family's groups first; then the toy kind's body against `sequences/reference.rs`.
- **"the walk left these counts at zero".** A walk no longer reaches what it is for. Find out why before touching a required count.

**A finding stays a finding.** A failure under your own change is a fault in that change. If the code on main breaks a rule, do not move the rule to counted, widen an exemption or reword it, and do not fix the core in the same breath: report the printed session, search the task store, and bring it to Leo. Only Leo changes `docs/evaluation-core-contract.md`.

## When a change is intended

- **A change to joining, following or missing** (`in_progress.rs`, `follow`, `join_or_miss`): the walks must still pass R2 and R4 on shapes and scopes. Re-apply the variants of "Shown to fail" that break the function you changed and see them fail. If the change closes finding F3, remove the group `[y]` of "two cells, one reading the other" and that walk's required "ran together" count in the same change, and see R2 and R4 hold there for cells.
- **Reader-first at every depth** (#11515): when it lands, assert R4 and R6 on "a picker leaving an arm over a shape" and drop that walk's requirement that they fail.
- **A new kind in the design model**: say in each family that uses it whether two of its nodes can be one computation and of which sort. A kind whose body waits on another node can be passed.
- **A new family** states its groups, the rules it asserts and, with a solve, R7's number per edit. Its first run on the unbroken tree decides each asserted rule, and one that fails there is a finding or a missing declaration, never a reason to weaken the rule. Choose its inputs so that the result it exists to catch has a key of its own.
- **A new walk** goes in `gate.rs` if its family is one of the eighteen of `eval-core-snapshot-function` and in `gate_runs.rs` if it is one of the six added here; `gate_walk.rs` holds what both share, and neither gate file imports the other. Only the tests under `snapshot_function::gate::` have the merge gate's 1,800 s ceiling and its priority; a walk in `gate_runs.rs` has the default 1,200 s, so keep those small. Give it a twin in `snapshot_function_wider.rs`, run that twin once before landing, and time both against the rule under "What the run checks cost".
- **A new way to take demand away** is a cause: add it to `runs.rs::is_cause`, or R3 and R4 will judge sessions they should not.
- **A change to what is filed, or the store being trimmed** (#10573): "results filed" stops being "distinct computations completed". R1, R2 and R4 need another instrument then.
- **Cost**: the run checks add about four tenths to a walk's CPU time: the per-step judging, and R1's second core in each session with a cause. They may not make a test the slowest of its tier ("What the run checks cost"). Shorten how far a walk's runs are judged before weakening a rule, and give the reason in that section's table.
- **If finding F4 is ruled and the core changed** (#11667): take `runs_judged_one_move_shorter` off the wider measure chain test and see R2 hold at seven moves. **If F5 is** (#11668): take it off the wider held-shape test and see R6 hold there; if the change also keeps a run for a request that has had no turn (Q3), R6's stretch of need can lose its narrow wording.

## Findings the walk records

None is fixed here. Each is Leo's to rule on.

- **F3, two snapshots alike asked together run one computation's body twice (decision gate #11607).** Found by this check on its first run against main. `x = cell[a]`, `y = cell[x, b]`, and an edit nothing reads: `open [y] on snapshot 1; open [x, y] on snapshot 2; run` starts three cell bodies for two computations. It needs the two cells to share the key after their first read: with `x = cell[a, one]` it does not happen. Walked by "two cells, one reading the other", chain: 49 of the 1,906 sessions whose runs it judges (328 of all 11,410), counted and required to stay above zero.
- **F4, after an earlier request ends, one computation asked on two snapshots alike starts two bodies in one turn (decision gate #11667).** `s = shape(side)`, `m = measure(s)`: `open [m]; open [m] on side := 2; turn; wait; open [m] on u := 1 from that; end request 1; wait; run` completes two measure bodies, each with its section, for the one measure of the side-2 box; without the `end`, one for each box. Found two moves past the gate by R2 in the wider measure chain walk, which therefore judges the runs to six moves of seven. No walk judges it.
- **F5, a box in flight is dropped when its request ends though a live request on a snapshot alike has asked for the same shape and had a turn, and it is made again (decision gate #11668).** On "a picker beside a held shape", nine moves. Found two moves past the gate by R6 in the wider held-shape walk, which therefore judges the runs one move short. No walk judges it. Q3 below is the same without the turn.
- **Reader-first is applied one read deep (#11515, ruled: it should apply at every depth).** Walked by "a picker leaving an arm over a shape": a shape below a reader that left is built for the edited snapshot though nothing needs it (R4's last equality fails in 12 sessions, R6 in 13). Counted and required.
- **F2, a record check works a member out under the record's first supposed outcome, which no fresh evaluation does (decision gate #11600).** Not seen by any walk: the oracle makes the same record checks.
- **F1, a ring found through a waiting lookup starts a member's body twice** (the event task #10723 owns from its paths-resolved side). On the ring family R3 and R4 are counted, and fail in thousands of sessions for this and for the ring's discarded bodies together; the walk does not tell the two apart.
- **Q3, a run in flight is dropped at an `End` or a `Replace` though a request that stays live will need it, where that request's lookup is queued and not yet stepped.** `open [m]; turn; open [m] on u := 1; end request 1` makes the box twice. Contract 10's "work that a live request is waiting on" is not broken as written. R6's stretch of need is defined so as to close at that `End`. Filed with F5 in #11668.
- **Q1, a run that a live request's lookup has joined is dropped when its view closes.** `joining.rs::a_lookup_joined_to_a_run_under_a_trial_view_that_closes_resumes_its_own_lookup` pins it as built. The family "a trial that makes a box" walks the session; no rule judges it there.
- **Q2, a lookup inside a view that reaches a record never joins a run in flight at that key.** Not walked.

## Not covered

- **What was there last time** (#10572; contract 5.7). No family's kind uses `previous`. That a reader of a result returned again runs no body, because the result keeps its content, is work this skill would judge, but a family holding such a kind answers by history, which the reference interpreter judging the same sessions would refuse by design. It is checked by `previous::returning_the_previous_result_keeps_its_content_and_spares_its_readers`, and the rest of the leaf by `tests/eval_core/previous.rs`, `tests/eval_core/previous_questions.rs` and the random sequences' G0 with its `warm` and `warm_solve` features (`sequences/warm_draws.rs`, `warm_solve_draws.rs`, `warm_told.rs`), whose check 2 and order check are handed the session's warm results. Leo's ruling of esc-10572-4 (2026-12-13) added two rules no walk reaches either. A run under a view is handed nothing from last time and runs cold (`Indexes::previous`): `previous::previous_is_last_final_answer_outside_views_and_changed_covers_only_reads_made`, `previous_questions::q_c13b_a_node_under_a_view_is_handed_nothing_and_its_solve_keeps_its_claim` and `previous_questions::q_c13c_after_a_commit_the_inner_warm_result_is_found_as_its_trial_saw_it` check it; the second also counts the warm bodies its trials run. A run that returns the result it was handed and calls no `keep` carries forward the state it was handed (`finish::content_and_state`): `previous::a_result_returned_again_by_a_run_that_kept_nothing_carries_the_state_it_was_handed` checks it. The rest of the ruling is checked by `previous_questions::q_c12_a_result_returned_again_is_compared_with_the_returning_run`, `warm_answers_stay_within_tolerance_of_cold_along_a_chain_of_small_edits` and `state_kept_by_a_run_that_answers_a_failure_reaches_the_next_run_through_previous`. Reaching these rules from a walk is task #11771.
- **The longest sessions of five walks**, where the runs are judged one move short (the table under "What the run checks cost"). In the gate that is the five-move sessions of the two-cells chain walk, 9,504 of its 11,410; its wider twin judges them in the offline lane. The wider requests and budgets walks judge the runs no further than their gate walks do. The seventh move of the wider measure chain walk and the last move of the wider held-shape walk are where F4 and F5 fail.
- **Sessions two moves past the gate, with three snapshots in flight and an older request ended.** Both findings of 2026-12-10 came from there, in two of the five wider walks of that length; the other three pass with the runs judged throughout. No other walk goes that far.
- **The equality "work kept equals what live requests wait on" as a statement about the core's tables.** No host call shows the nodes in progress, and this check adds none. What is checked is what a host can see of it: R5, R3 and R6. The code departs from the equality on purpose in four places: the nodes `break_rings` last started again, kept with no waiter until the next drop pass; each unpaused confirmation's current entry; the nodes of a closing view (Q1); a queued lookup, which keeps nothing (Q3).
- **When, within a session, work was done.** R1 compares over the whole session. Work for an ended or replaced request that goes on while another request is unfinished files a result an earlier held demand admits; R5 speaks only once the core is quiet. R3 stops at a session's first cause and does not resume.
- **The exempt kind of a family with twins, passers or F3.** A core that ran cells again would pass on those families; the others assert cells.
- **Work inside one turn after a budget ends a request.** The oracle evaluates each held demand without a budget. The named tests of `budgets.rs` judge that.
- **Solves beyond R7's hand-stated numbers.** No family with a view asserts R0, so an extra body a record check or a trial runs, completing and filing, passes (F2 is one).
- **Kinds outside the design model:** a body with two sections and a read between them, a body that declares two children, failures outside the inputs. The named tests of `joining.rs`, `last_waiter.rs` and `outside.rs`.
- **Rings:** counted only; `cycles::breaking_a_ring_of_three_cells_through_its_lookups_runs_each_cell_s_body_once` asserts that the bodies `break_rings` starts again are kept. **Boxes under a view:** R6 and the older box check judge plain designs.
- **Schedules** (#10948), **results that are not deterministic** (every family's kinds claim determinism, and no walk re-runs a claim), **trimming** (#10573), **priorities and the time budget, and dropping work for a snapshot nobody wants** (#10575), **the `rested_on_alternatives` setting** (every walk keeps every record).
- **Growth with a design's size** (#10926, #11524, #11529): the growth tests. **Store lookups and index entries touched:** not bounded here; `eval-core-snapshot-function`'s P8 bounds paths resolved on an inheriting step from a settled source.
- **A core built on another core's store** (`eval-core-store-validity`). Sessions longer than the bounds, designs outside the families, the instance layer.
