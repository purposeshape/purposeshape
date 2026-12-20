---
name: eval-core-released-once
description: "Check a change to how the new evaluation core (crates/reify-eval-core) holds, releases and hands on what a result keeps inside a resource, against its promise that what is held is released once, on its resource's thread, after its last holder lets go, and is never used after. Use when a change touches src/held.rs, resource.rs, reach.rs, section.rs, job.rs, past_core.rs, trim.rs, serve/section.rs, the removal of results in store.rs (remove_results, let_go_upward, selected, clear), or drain, trim, prune, hand_over, deliver_one, take_in, waiting_on, release, end, into_store, selected_store, add_resource or the Drop of executor.rs, Task::begin_section, waits_on, resume, abandon or discard of task.rs, Reruns::deliver of rerun.rs, the field order of Executor, or tests/eval_core/released_once/, held_record.rs or the toy kernel in toy.rs; when that test or a 'T10' breach in the snapshot-function walk or the random-sequence test fails; or when asked whether the core can leak a kernel's shapes over a long session, release one twice or on the wrong thread, use one after its release or outside its reach, or give a section's product to a run that did not start it. NOT for: which answers a host is told (use eval-core-snapshot-function), where a stored result is found (use eval-core-store-validity), which bodies run (use eval-core-no-extra-work), the order of trimming or a store budget's arithmetic (tests/eval_core/store_budget.rs), release inside a real geometry kernel, the old engine (crates/reify-eval), or the instance layer."
---

# What is held is released once, where it must be, and never used after (the evaluation core)

**The property.** What a result holds inside a resource is released once, on that resource's thread, after its last holder lets go; it is used only on a resource that reaches it, and never after its release. A section's product, and its notes, reach only the run that started the section. (Contract 5.5, 2.5, O10, O11; statement T10 of the model-checking catalogue, entries C34 and C31.)

**The harm when it breaks.** A kernel leaks until a long session runs out of memory, or a section uses a freed or foreign shape: another box's volume with the toy kernel, undefined behaviour with a real one.

A **resource** is an outside thing that lives alone on a thread of its own (`Core::add_resource`), such as a geometry kernel. A **section** is a body's exclusive call onto it (`cx.exclusive`). A **held thing** is something a section made inside the resource and wrapped with `Section::hold`: dropping its last `Held`, anywhere, queues its **release** on the resource's thread. **To let go** is for a holder to drop what it holds. A **reach** is the set of resources, each on its own core, that may use one another's held things. The **toy kernel** is the test bed's stand-in for a geometry kernel (`tests/eval_core/toy.rs`); it makes numbered boxes.

The check is a bounded exhaustive enumeration on the real crate through its public interface, judged by a record the toy kernel keeps. It is not a model and not a proof: a pass covers the designs, moves and bounds below and nothing else. It enumerates orders of the host's calls because those decide what the core holds: every body runs on the calling thread, and a finished section is delivered only by `wait`, `run` or `drain`. The crate has no `unsafe` block, so that a thing is released at most once, and not while a `Held` of it exists, follows from ownership; what can go wrong is a holder that never lets go, a release nobody waits for, a release or a teardown in the wrong place, and a product handed to the wrong run. No verifier that runs on Rust is installed on this host, and a hand model of built code would only show that the model is right.

**What it cannot enumerate: thread timing.** A release runs on its resource's thread when that thread gets to it. The walk plays every order of the host's calls, not every interleaving of the host's thread with a resource's. So the check asserts what must hold at every instant after every step, and what must hold once `Core::drain` or a core's drop has returned or the record shows a thing happened; it asserts on no clock. Whether the core may carry a `cfg(loom)` switch so that those interleavings can be walked is a question put to Leo on gate task #10948 and not ruled. The order in which finished sections of two resources are delivered waits on the same task.

**Shared files.** `executor.rs`, `task.rs`, `store.rs`, `trim.rs`, `index.rs`, `requests.rs` and `intermediate.rs` are also in the coverage records of one or more of the skills `eval-core-snapshot-function`, `eval-core-no-extra-work`, `eval-core-store-validity` and `eval-core-trial-truth`. For a change to one of them, follow each skill whose record names what you changed.

## What the contract says, and what the check adds

A failure of a rule the contract states is a defect of the engine. A failure of a rule the contract does not state is first a question for the project owner, Leo.

| Stated in Part A of `docs/evaluation-core-contract.md` | Where |
|---|---|
| a held thing is released on its resource's thread when the last holder lets go | 5.5 |
| what a trim may not remove: what an index of a live snapshot, a view open there, an evaluation reading it, another stored result, an answer the host keeps, or another store holds | 5.5 |
| a core dropped with holders outside it: each resource stays on its thread until all it made is released, or, if dead, dropped; with no holder outside, every release has run and every resource is dropped before the drop returns | 5.5 |
| a thing read through its `Held` on a resource of its type outside its reach panics, and that resource is dead from then on | 5.5 |
| a body dropped while its section runs, or while it holds what a section made: the thing is released | 2.5 |
| a resource keeps no held thing | O11 |
| at most one run at a time for a path in a snapshot | 7.7 |

| Asserted by the check, not a sentence of Part A | Why the check asserts it |
|---|---|
| "once": no thing is released twice | `Release::release` takes the thing by value; the catalogue's C34 |
| a thing is never used after its release | ownership: a section reads a thing only through a `Held` it holds |
| after `Core::drain`, the core's own resource holds exactly the things still held | `drain` is a call of the build plan's host interface (`docs/prds/evaluation-core.md`, 5.2), "until ... no release is waiting to run"; the contract does not mention it, and Leo has ruled that `drain` is to stop promising it ("Finding F1, held in place") |
| a release for a dead resource is skipped, and the drain still returns | the catalogue's C34; the contract says only that a dead resource's things are dropped at the core's drop |
| a section's product, notes and partial results reach only the run that started it | the catalogue's C31 |
| a body is polled only when owed | the catalogue's C31 |

Never asserted, because the contract leaves it open: the order of trimming after trial results; when a release runs relative to the host's next call, except at a drain and at a core's drop.

## Run it

```
cargo test -p reify-eval-core --test eval_core released_once:: -- --nocapture
```

Forty-five tests: seventeen walks and named sessions, the test that holds finding F1, four tests that show a rule failing on a wrong kind, kernel or model, and twenty-three unit tests of the check's own rules and model. About 38,600 sessions. After the build, in the dev profile, a passing run took about 100 CPU-seconds, and between 2 and 4.5 minutes of wall time on 32 cores at load averages between 155 and 270 (2026-12-16 and 17). `--nocapture` prints one line per walk with what it reached.

**Every run, passing or failing, prints things that look like failures.** Two tests of `shown_to_fail` print the breach they expect, with a session's moves and a record: one Q7 breach ("is held, and the model names no holder of it") and one B1 breach ("stamped run 0, not run 1"). The toy kernel's thread prints `the toy kernel dies` wherever a walk kills it on purpose, and `a held box is live` once, for the wrong kind that uses a box after letting it go. None of these is a failure. Go by the `test result` line and the list under the last `failures:`.

**To read a failure, run it again without `--nocapture`.** libtest then prints only the failing tests' output, each under `---- <test> stdout ----`, and the expected breaches above do not appear. A walk stops at its first breach, so a failing run ends within seconds of it; the lines to read are those after "these rules break:".

**A run that does not end is a failure.** The walks wait on gates and on the kernel's record with no clock, so a broken core can leave a test waiting for ever: a drain that never returns, a core's drop that never returns, a release that never runs. Run it under a limit when you have changed the covered code:

```
timeout 900 cargo test -p reify-eval-core --test eval_core released_once:: -- --nocapture
```

Exit status 124 is the limit. libtest's lines `test <name> has been running for over 60 seconds` then name the tests that hang; "Reading a failure" says what each means. In the merge gate nextest's own limit ends such a test.

The same rules are also judged inside two walks that belong to other checks, at no extra session: every session of the snapshot-function walk (`snapshot_function::`, skill `eval-core-snapshot-function`; a breach there is a mismatch whose check reads "T10, what is held is released once ...") and every case of the random-sequence test (`sequences::g0`; a breach there is a mismatch that begins "after event N", then "the toy kernel's record breaks"). A change to the covered code is checked by all three commands; the first is the one this skill describes.

## What a test can see: the kernel's record

The toy kernel keeps a record (`tests/eval_core/held_record.rs`; a `toy::World` holds one, since a world numbers its boxes and several kernels may share it): an append-only list of events, each with the thread it happened on. Every append takes the one lock the world's boxes take, so the list is an order in which the events happened.

| Event | Noted by |
|---|---|
| made (a thing, and a box's side) | `ToyKernel::make_box` |
| let go | the drop of the thing's last owner, on the dropping thread |
| released | `Release::release` for the box, which the core calls |
| used | `ToyKernel::measure`, `mark`, `is_marked`, before the kernel looks the box up |
| torn down | `Drop for ToyKernel` |
| died | `ToyKernel::die`, just before it panics on purpose |

**"Let go" is the check's own account of "still held".** `make_box` hands a box out as a `toy::HeldBox`: the core's `Held` with a private witness declared before it (`held_record::Witnessed`). When the last owner of the value the box lives in drops it, the witness's drop notes "let go" on that thread, and only then does the core's `Held` send the release. So a box is held from "made" to "let go": exactly while some owner still owns it, whoever that is (the store, an index, a body, a queued section's closure, an undelivered product, an answer or a store the host keeps, another core). The check reads neither the core's store nor a count of the core's to know this.

A **reading** (`World::record()`) is an immutable copy of the list. Every rule is a pure function of a reading. Where no drain and no drop reaches (a thing whose core is gone; a thing another core's resource made), a walk waits on the record (`World::wait_until`), with no clock.

## The rules

`released_once/rules.rs` holds the rules of a reading (`Rule::says` gives each one's sentence), and `released_once/run_rules.rs` the rules of runs. "A thing of the core" is one that core's own resource made. "After a drain" is after `Core::drain` returned on that core, and never after a `wait` or a `run`.

- **Q1, never released while held.** Every release of a thing comes after its last holder let it go. After every step, in every walk.
- **Q2, released at most once.** After every step.
- **Q3, where it must be.** A thing is released on the thread that made it. A resource is torn down on its own thread, after every release of what it made, and, unless it died, with all of it released. After every step.
- **Q4, nothing let go stays.** After a drain: every thing of the core that was let go, on the host's thread or on one of the core's own resource threads, has been released, unless its resource died. So the core's resource holds exactly the things still held. A thing another core's resource made is not judged here (finding F1, below).
- **Q5, never used after.** No use of a thing comes after its release, and none names a handle its world never made. After every step.
- **Q6, everything is let go in the end.** Once the host has ended every request, dropped every snapshot value, answer, event and store it holds, and the core has drained, trimmed and drained: no thing of the core is held, and every one whose resource did not die is released. This is the rule that sees a holder inside the core that never lets go; Q4 cannot, since such a thing was never let go.
- **Q7, held exactly while a named holder holds it.** In the holders family only: after every move and the drain that follows it, the box is held if and only if the family's model (`held_by.rs`) says a holder still holds it. The model is contract 5.5's list, written by hand for one design: the store, until a trim that finds no other holder (a trim repeats until it removes nothing); the index of each snapshot that answered the node, until the first pruning call made while the host holds no value of the snapshot and no live request is on it; an answer the host keeps; the events not yet taken; a store the host took; a stored result that refers to it, while that result is itself held.
- **Q8, a dead resource's releases are skipped.** Once a resource died, no release runs on it (judged after every step, in every walk), every drain still returns, and a section asked of it ends its node with its death (both in the dead-resource family).
- **Q9, past the core.** A resource is torn down only once every thing it made was let go. Once every holder of a thing has let go, its core's drop included, the thing is released, unless its resource died, and its resource is torn down.
- **Q10, refused outside its reach.** A thing read through its `Held` on a resource of its type outside its reach is neither used nor released there, and the reading node ends with a failure outside the inputs, as each later section on that resource does. Inside its reach it is used on the reading resource's thread and gives its own volume.
- **Q11, clean when the drop returns.** Once the drop of a core no one outside holds a thing from has returned, with no wait: every thing of the core whose resource did not die is released, and every resource of the core is torn down.
- **B1, a section's product reaches only the run that started it, and reaches it.** A kind of the check's own stamps each product, progress note and partial result with the ordinal of the run that started the section. No run is given a product stamped with another run's ordinal; the host is told no note and no intermediate answer stamped with the ordinal of a run that was not alive during that call; a run that completes was given the product of each of its sections.
- **B2, a body is polled only when owed.** A run that completed after n requests was polled n + 1 times; one dropped after n requests at most n + 1 times; and no node is told it waited outside the core.
- **B3, nothing panics.** No host call panics the core, and no node ends with its body panicked.
- **B4, one run for a node while its demand stands.** While no request was ended or replaced since a node's run started, a second request for the node starts no second run and drops none, and at rest one run started and one completed.

There is no Q7 outside the holders family, and no rule named for the rest of catalogue entry C31. "An index entry is written once" cannot be seen from outside (a legal overwrite exists). "The wait relation is well formed" and "each reading is replied to exactly once" show only as B3 (the panics the executor raises when they break), as B4, and as the counts the checks `eval-core-snapshot-function` and `eval-core-no-extra-work` already judge. That is all this check claims of them.

## Families and walks

Code: `crates/reify-eval-core/tests/eval_core/released_once/`. Each walk is a gate test in `gate.rs` that fails on a breach and on a count it must reach left at zero (`reached.rs`), so a walk that passes by reaching nothing shows. A breach prints the session's moves in words, when the record was read, each rule broken, and the whole record.

**The holders family** (`holders.rs`, model `held_by.rs`). One design: `sh = shape(side)`; two identical instances, each `scope { s = shape(side) }`, which answer with `sh`'s one result and so one box; `rf`, a result that refers to the box (`trim_kinds::Refers`); `ms = measure(sh)`. Two snapshots, B edited from A in an input no node reads. The setup answers every path on both, keeps the answer of `sh` in the host, takes a store (`Core::selected_store`), and leaves the last events untaken. Then seven letting-go moves: end the request on A; drop A's value; end the request on B; drop B's value; drop the kept answer; drop the taken store; take the events. After every move the walk drains and judges Q1 to Q5, Q8, Q9 and Q7; at the close Q6, then the core's drop and Q11.

| Walk (gate test) | Extent | Sessions |
|---|---|---|
| `in_every_order_of_letting_go_the_box_is_held_exactly_while_a_named_holder_holds_it` | all 5,040 orders of the seven moves, each under three trim schedules: a trim after every move; one after the last only; one at one earlier place and one after the last | 15,120 |
| `the_box_kept_only_through_the_result_that_refers_to_it_goes_at_the_trim_after_its_answer` | the host keeps the answer of `rf` in place of `sh`'s; the 720 orders whose last move drops it, a trim after every move | 720 |
| `a_request_handle_dropped_without_end_keeps_the_box_until_the_core_is_dropped` | a request handle dropped without `end` in place of ending it, at every place, under eight trim schedules; Q6 only after the core's drop | 112 |

The whole extent of the first walk, eight trim schedules for each order (40,320 sessions), was walked once on the unbroken core on 2026-12-16 and passed; the gate keeps three schedules.

**In flight** (`in_flight.rs`, kind `carries.rs`, model `flight.rs`). On a gated toy kernel, a kind of the check's own, `Carries`, reads two shapes with one `read_all`, publishes what it read as a partial, then runs a section of its own that waits at the gate and measures both boxes. So a box is held in turn by a reading that waits on the other shape, by an intermediate answer, by a running body across its section, and by a queued section's closure. Every sequence of up to eight moves: open a request (for the `Carries` node; for a shape alone); end one; `Turn`; let the section at the gate through; `Wait`; `Drain`; `Trim`; drop the snapshot's value. Judged: Q1 to Q3, Q5, Q8 and Q9 after every move, Q4 after each `Drain`, Q6 and Q11 at the close. No Q7.

| Walk (gate test) | Sessions |
|---|---|
| `a_box_held_in_flight_is_released_once_on_its_kernel_s_thread_and_never_used_after` | 10,757 |
| `a_body_holds_its_boxes_across_its_own_section_and_comes_back_from_it` (a named session) | 1 |
| `a_queued_section_uses_its_boxes_once_every_request_was_ended` (a named session) | 1 |

**Past the core** (`past_core.rs`). From the holders setup: the core dropped, or turned into a store, with the kernel live or killed first, and the holders left outside it (the kept answer, the taken store, the taken events, the store `into_store` gave) letting go in every order, the core's end at every place among them. Where a holder outside was the box's last, the walk waits on the record for the kernel's teardown and judges Q9; where the core's end came last, Q11 at once.

| Walk (gate test) | Sessions |
|---|---|
| `past_its_core_a_box_is_released_once_on_its_kernel_s_thread_when_its_last_holder_lets_go` | 204 |
| `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns` | 1 |
| `a_core_dropped_with_a_product_taken_in_and_undelivered_is_clean_when_the_drop_returns` | 1 |

**A dead resource** (`dead.rs`). The holders setup, then the kernel killed by a section that calls `ToyKernel::die`; every order of five letting-go moves with a trim and a drain after each; a fresh section asked of the dead kernel; the core's drop. And one gated session in which the box's release is queued behind the section that kills the kernel.

| Walk (gate test) | Sessions |
|---|---|
| `on_a_dead_kernel_every_release_is_skipped_and_every_drain_returns` | 120 |
| `a_release_queued_behind_the_section_that_kills_the_kernel_is_skipped` | 1 |

**Another reach** (`reach.rs`). Core A makes the box. Core B is built on A's store (`into_store`, or `selected_store` with A dropped or alive), its kernel in A's world, which is A's reach, or in a world of its own. B measures the box; A is dropped before or after; B lets go in four orders. Two live cores that share a store keep each other's results (contract 5.5: "neither trims it while both exist"), so the box goes only once one core is gone, and the model says so.

| Walk (gate test) | Sessions |
|---|---|
| `a_box_is_used_inside_its_reach_on_another_core_and_refused_outside_it` | 42 |
| `reach::another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last` (finding F1, below) | 1 |

**A second resource type** (`two_resources.rs`): a lathe of the check's own with a record of its own, beside the toy kernel on one core; a box and a part let go in both orders. `things_of_two_resource_types_on_one_core_are_each_released_once_where_they_were_made`, 2 sessions.

**The executor's bookkeeping** (`bookkeeping.rs`, kinds `stamped.rs`, model `ledger.rs`, rules `run_rules.rs`). On a toy kernel gated at a section's entry and after its note: `Stamped`, whose first section makes a box and whose second measures it, every product, note and partial stamped with its run's ordinal; a cell; and `ReadsBoth`, whose one read awaits both. Every sequence of up to seven moves: open a request for `Stamped`; a second one; one for `ReadsBoth`; end one; replace a demand with nothing, and back; let the section at a gate point on to its next; `Turn`; `Wait`; `Drain`. So a successor run starts while its predecessor's section waits at its entry, waits after its note, is let through and not delivered, or is its second. Each session closes by playing out what is in flight with its requests still live, so that a product or note a dropped run left behind arrives while its successor runs.

| Walk (gate test) | Sessions |
|---|---|
| `products_and_notes_reach_only_the_run_that_started_their_section_and_polls_are_owed` | 10,895 |
| `a_re_run_is_given_only_its_own_sections_products` (with `Builder::rerun_claims`; up to five moves; only B1's "no foreign product", B3 and the release rules) | 612 |
| `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` (a named session) | 1 |
| `two_requests_for_one_node_start_one_run_which_completes` (a named session) | 1 |

**The walks never block on a correct core.** On a gated kernel `Core::wait` and `drain` block for ever while a section waits at the gate, and `GateKeeper::entered` blocks for ever on a section that will not come. Each gated walk therefore keeps its own model of the kernel's queue (`flight.rs`, `ledger.rs`): sections started against sections let through and delivered. A gate move, a `Wait` and a `Drain` are offered only where that model says they cannot block. `Turn::SectionsRunning` is never used for this: it counts sections already let through.

## Finding F1, held in place

`Core::drain` on core B returns without waiting for a release of a thing core A's resource made, when B was the last to let go of it. The count of releases a drain waits on is kept by the core whose resource made the thing (`held.rs::ReleaseHome::send`; `resource.rs::Resources::start`), whichever core drops it. B can be the last holder once A is dropped or turned into a store. The thing is still released, once, on A's resource thread: Q1 to Q3 and Q9 hold there. What does not hold is the doc of `Core::trim` in `src/host.rs` ("`drain` waits for it") for a thing another core's resource made. The contract does not mention `drain`.

**Ruled on 2026-12-17** (decision #12205). Leo asked whether a drain should wait for a release at all, was told that only the core's own tests call `drain` and that kernel memory, shutdown and answers do not rest on the wait, and chose: `drain` promises nothing about releases, and the settled moment a test needs is given by whatever owns the resource, on that resource's own count. `docs/prds/geometry-on-the-core.md` carries it (ruling R-D, 5.2 rule 7, decision D28). Its leaf α removes the per-core count of pending releases, `Report::Released` and `Core::drain` itself, which without that wait does what `run` does, and gives a wait on the program that owns the resources. The ruling changed no code and no doc comment. What is built is that a drain waits for the releases queued to a resource of its own core; `docs/prds/evaluation-core.md` says so beside its host listing. The docs of `Core::drain` and `Core::trim` in `src/host.rs` still read as they did, "`drain` waits for it", until leaf α rewrites them: `host.rs` is in the coverage record of `eval-core-store-validity`, whose gate asks for that check to be confirmed again on any change to the file, a comment included.

When leaf α lands, this check moves in the same change, as the plan's leaf says: "after a drain" becomes "after `run` and the program's wait for releases" wherever a rule or a walk says it; Q4 is then judged for every thing, whichever core's section made it; the test below is removed; and the rows under "Shown to fail" about the count of pending releases and its acknowledgement lose their subject and are made again against the wait.

Until then:

- Q4 is judged for a core's own things only, and the reach family waits on the record wherever B let go last.
- `reach::another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last` holds A's release at a point of the toy kernel's (`toy::ungated_holding_releases_in`) until B's drain has returned, and asserts the release had not run. It passes today. **On a core whose drain waits, this test does not end**: it prints, before the drain, what that means and what to change (judge Q4 for another core's things in the reach walk, and turn the test into that rule). The ruling asks no drain to wait for that release, so a change that makes this test hang has done something nobody asked for: read it before following what the test printed.

## Coverage record

Last confirmed on 2026-12-18 against the code of `task/11524` after its review's amendment pass, at its commit "amend: debug-assertion checks of `loose` and the wanted roots; must_use where Loosened is carried; Waits' tests beside Waits (task 11524)", the branch's last commit to change the crate's source, which lands on main with #11524 (the same sync commit). In the covered files the pass changes what the core does only where debug assertions are on, as in the gate's dev build, and there only by panicking where the executor's own bookkeeping disagrees with itself: `Executor::check_loose`, which `drop_loose_work` calls once the roots are synced, checks that every node in progress that no demanded path waits on is in `loose`, and `Executor::check_wanted_marks`, which `sync_roots` calls first, that the nodes `Mark::Wanted` is on are the nodes live requests want (`Requests::wanted`). Each reads through an uncounted view, `every_node_in_progress` (over which `nodes_in_progress` now counts) and `Waits::marked_uncounted`, so no counter moves; in a release build each returns at its first line. The pass also put `#[must_use]` on `finish::Answered`, `finish::FailedOutside`, `requests::Replaced` and `Requests::replace_demand`, said in `Loosened`'s doc where the compiler's check of it stops, and moved the support forest's two unit tests, unchanged, from `waits/demanded.rs` into a test module of `waits.rs`. In the test bed, the pass's later commits changed three things. `toy.rs`'s `Work` is main's again: the counters G1 asserts on, with derived equality and no bookkeeping steps, which `adverse_designs::bench::Cost` now carries, measured over the same span. Scenario 18 in `cycles.rs` also checks that its six orders of the keys tell the ring's answers in six orders. The doc of group F's sixth design in `adverse_designs/from_review.rs` gives what a trace of it measured. The checks were run in one run of the whole `eval_core` binary built from the branch's commit "docs(eval-core skills): the records the amendment of task/11524 owes (task 11524, step-16)", whose crate source is the pass's, in the dev profile and so with both checks armed (`cargo test -p reify-eval-core --test eval_core -- --nocapture`). Every walk passed with its required counts above zero, and neither check fired: neither message appears in the run's output. The run held 151 tests of `snapshot_function`, 25 of `store_validity`, 52 of `trial_truth::` and 45 of `released_once::`: 1,169 passed, 0 failed, 84 ignored (2026-12-18, 758 s of tests, at a load average of 22 to 122). This check has no wider walks. Of what this record covers, `executor.rs` gained the two checks, which let no holder go, and `every_node_in_progress`; `requests.rs` gained a `#[must_use]` on `Replaced` and on `replace_demand`, and `Request` still has no `Drop`; `waits.rs` gained the support forest's two tests, moved unchanged from `waits/demanded.rs`, whose only other change is `Loosened`'s doc. No function this record lists changed what it releases or when. `toy.rs`'s `Work`, which this check does not read, is main's again. Since the pass put `check_loose` at the head of `drop_loose_work`, the row `drop_loose_work` withdraws nothing was applied again, built into a test binary of its own, run on `released_once::` under a limit of twenty minutes and dropped. It is caught as the row now says: five tests fail, three of them first by `check_loose`'s panic at a later drop, and the test the row says does not end did not end within the limit. No other row was applied again: no line another row alters changed. Both probes stay at #11524's sync commit.

Before that, last confirmed on 2026-12-18 against the code of `task/11524` (leaf β of `docs/prds/evaluation-core-one-cheap-look.md`) at its commit "docs(eval-core β): how long a restart mark lasts, as built and as scenario 18 shows it enough (task 11524, step-11)", the branch's last commit to change the crate's source, which lands on main with #11524 (#11524's sync commit, `git log -1 --format=%H --grep='^Merge task/11524 into main' main`, which prints nothing until the merge is on main). The check was run on the tree of the branch's commit "Merge main into task/11524", which merged main `85dbe61047`; no file under `crates/reify-eval-core/src/` changed on main between `6c50faea7f` and `85dbe61047`. #11524 changed in what this record covers: `prune` keeps its rule and asks `Waits::awaits_work_on` whether a demanded path waits on work on a snapshot, in place of building `awaited_work`, and looks for work in progress on a dropped snapshot only where an index was dropped; `end`, like every other place that ran `drop_work_not_awaited`, withdraws by `drop_unawaited_work` and `drop_loose_work`, which take each node a change to the wait relation handed back as loosened or that came into progress undemanded, and withdraw it, abandoning a body as before, while it is in progress and `Waits::is_demanded` says no demanded path waits on it; the mutators of `Requests` put the roots of demand on and off in `Waits` (`Mark::Wanted`) and hand back what that loosened, and let no holder go themselves, and `Request` still has no `Drop`; `Drop for Executor` resets the confirmations with the counters' tally of bookkeeping steps, and `resources` is still the last field of `Executor`. No other function this record lists changed. In the test bed this check reads, main changed `logged.rs`'s `Counting`, which notes a completed body that failed outside the inputs (#12187), the snapshot-function driver's count of faults (`faults_spent`, #12187; `Driver::record` and `let_go_and_drop` are unchanged) and `sequences/session.rs` (#12012: its check 2 and order check use the offered crate); #11524 changed `toy.rs`'s `Work`, which this check does not read. In a run of the check alone (`timeout 1200 cargo test -p reify-eval-core --test eval_core released_once:: -- --nocapture`; 2026-12-18, 194 s of tests at a load average of 140 to 215) every walk passed with its required counts above zero and its sessions as "Families and walks" gives them: 45 passed, 0 failed. Following "When a change is intended", the rows of "Shown to fail" over code #11524 changed were applied again at that tree, each built into a test binary of its own, run on `released_once::` under a limit of twenty minutes and dropped, and each was caught as its row now says: both `prune` rows; `finish` reading an answered node's waits without releasing them; and `Waits::forget` leaving the waiter in the inverse direction, which passes here and fails its named test. A new row, `drop_loose_work` withdrawing nothing, is caught by this check's walks, so `waits.rs` and `waits/demanded.rs`, where that decision is made, join the first probe below. Both probes now diff from #11524's sync commit.

Before that, last confirmed on 2026-12-17 against the code of `task/11996` at its commit "amend: what a run's node answers with after filing is store::Answering, at a key or unfiled (#11996 review 2)", the branch's last commit to change the crate's source, which lands on main with #11996 (`git log -1 --format=%H --grep='^Merge task/11996 into main' main`, which prints nothing until the merge is on main). #11996 changed in the covered files: `trim::is_kept` takes the result's key and keeps a failure or an absent result only while an entry of an open index was answered from that key (`Indexes::failure_and_absent_keys`, in place of `failure_and_absent_contents`), never because another answers with the same content (contract 5.5 as amended under esc-11996-3); `Executor::trim` and the budget check hand it those keys; `Store::file` and `file_rested_on` report the key of the result they keep, and `index.rs` gives `Entry` a field, `stored_at`, that holds it. A value is kept by its allocation as before, and `unkept`, `Store::remove_results`, `selected`, `clear`, `Indexes::prune` and `Index::unkeep` are unchanged. At that commit, a review amendment that changed no behaviour (`store::Kept { result, at }` became `store::Answering`, `At(key, result)` or `Unfiled(result)`, which `file_rested_on` returns in place of an `Option`, and from which `finish::filed` takes its answer and its key; no answer, claim failure or `stored_at` differs), the checks were run again from one `eval_core` test binary built there, each in a run of its own (2026-12-17, at a load average of about 100 to 165): every walk passed with its required counts above zero (151 tests of `snapshot_function` passed and 48 ignored, 345 s; 25 of `store_validity` and 19 ignored, 194 s; 52 of `trial_truth::`, 217 s; 45 of `released_once::`, 241 s). Before that amendment, the check was first run from an `eval_core` test binary built from the tree of the branch's commit "docs(contract 5.5): a trim keeps a failure or an absent result while an entry was answered from it, not by content (task 11996, step-3)", whose crate source is the step-2 commit's (2026-12-17, at a load average of about 130 to 160): every walk passed with its required counts above zero (45 passed, 349 s). Since `is_kept` changed, its row under "Shown to fail" was applied again and caught as it says. The new rule's two variants, no failure or absent result kept and every one kept, each built into a test binary of its own and dropped, pass every rule here (45 passed each): no family keeps a box beside a result that is not a value ("Not covered"). The trimming and store-budget tests and the sequences G0 catch them (`eval-core-snapshot-function`, "Shown to fail", "Trimming").

Before that, last confirmed on 2026-12-17 against the crate source of main `6c50faea7f`, whose last commit to change `crates/reify-eval-core/src/` is #10574's "amend: rustfmt this pass's own new hunks (#10574 review 1, 2, 3)" (`8b442d2856`). Every walk passed with its required counts above zero, in a run of the check alone and in a run of the whole `eval_core` binary (1,156 passed, 0 failed, 84 ignored), and each variant under "Shown to fail" was applied to that source. The check and this skill land with the merge of `task/t10-released-once-check`, which changes no file under `crates/reify-eval-core/src/`.

The check describes these, in `crates/reify-eval-core/src/`:

| File | What |
|---|---|
| `held.rs` | `Held::new`, its `Deref` (the reach check on every read) and `Drop` (the release is sent once); `ReleaseHome::send` (the count is the maker core's; the count before the send); `ThingsMade` |
| `resource.rs` | `Resources::add` and `start` (the thread and the count a section's things go home to), `mark_dead`, `pending_releases`, `acknowledge_release`; `serve` (a section, a release, a stop; a dead resource drops both unrun and still reports; the thread serves past its core until all it made is released); `Drop for Resources` (stop, wait, untaken reports, `join_unless_held`) |
| `reach.rs` | `ResourceMark::serve_here`, `refuse_unreached` (only a resource of the thing's type, only by reach) |
| `section.rs`, `job.rs` | `Section::hold`, `progress`, `emit`; `Job`, `Report` |
| `serve/section.rs` | `InFlight::start`, `arrived`, `deliver`, `starter`, `running` |
| `executor.rs` | `drain`, `wait`, `deliver_one`, `hand_over` (a product goes to a waiting re-run, then only to a task that waits on that section), `take_in` and `waiting_on` (a note or a partial reaches only the run that waits on its section), `trim`, `prune`, `end`, `drop_unawaited_work` and `drop_loose_work` (since #11524, in place of `drop_work_not_awaited`; which nodes they withdraw is decided by `Waits::is_demanded`, in `waits.rs` and `waits/demanded.rs`) as far as they let a holder go, `take_events`, `into_store`, `selected_store`; that `resources` is the last field of `Executor`, so every other holder is dropped before the resources are stopped |
| `task.rs` | `begin_section`, `waits_on`, `resume`, `abandon`, `discard`, `take_poll` |
| `rerun.rs` | `Reruns::deliver`, as far as a re-run is given no other run's product |
| `trim.rs`, `store.rs` | `trim::unkept` and `is_kept` (what keeps a result from `Core::trim`: a value while a holder beside the store shares its allocation; since #11996 a failure or an absent result while an entry of an open index was answered from its key, `Indexes::failure_and_absent_keys`), `Store::remove_results`, `selected`, `clear` |
| `index.rs`, `intermediate.rs`, `requests.rs` | `Indexes::prune` and `Index::unkeep` (a settled entry survives the end of its request until its index is pruned), `Intermediates::forget`; that `Request` has no `Drop`, and that the mutators of `Requests`, which since #11524 put the roots of demand on and off in `Waits` (`Mark::Wanted`) and hand back what that loosened, let no holder go themselves |

The check also reads these of the test bed, and a change to one changes what the check judges: `tests/eval_core/held_record.rs`; in `tests/eval_core/toy.rs` the kernel's notes, `HeldBox`, `World::record`, `Watch::home`, the gates (`gated_in`, `gated_after_progress_in`, `pass_gate`), `ungated_holding_releases_in`, `ToyKernel::die` and `Dies`; `tests/eval_core/logged.rs` (`Run`, `Counting`); `tests/eval_core/trim_kinds.rs` (`Refers`); `tests/eval_core/every_order.rs`; and, for the rules judged inside the other two walks, `snapshot_function/released.rs` with `Driver::record` and `let_go_and_drop` (the file also holds, since #11516, `released::Account` and `pending`, which read the record for the walk's account, `eval-core-snapshot-function`'s "The fingerprint", and judge nothing), and `sequences/released.rs` with `Session::released_once` and `trimmed_bare`.

To see whether the covered code moved since the record was confirmed:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/11524 into main' main)" -- crates/reify-eval-core/src/{held,resource,reach,section,job,executor,task,rerun,trim,store,index,intermediate,requests,waits,waits/demanded}.rs crates/reify-eval-core/src/serve/section.rs
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/11524 into main' main)" -- crates/reify-eval-core/tests/eval_core/{held_record,toy,logged,trim_kinds,every_order}.rs crates/reify-eval-core/tests/eval_core/snapshot_function/{released,driver}.rs crates/reify-eval-core/tests/eval_core/sequences/{released,session}.rs
```

Until that merge is on main, the probe inside each command prints nothing and `git diff` fails on an empty revision: compare with main `85dbe61047` then, whose test bed this record was confirmed with and whose crate source is the code before #11524. If either command prints a file, read the diff against this record before trusting a pass. Move the record forward only after you have confirmed, at the new commit, that the walks still reach the code that changed: the check passes, each walk's required counts are above zero, and for a change to a rule the variant for that rule under "Shown to fail" still fails. Use `/maintain-formal-verification-skill` to do that as a pass of its own (a user-level skill under `~/.claude/skills/`, not one of this repository's).

## Shown to fail

**In the tree.** These run with the check and keep each rule able to fail:

| Wrong thing, in test code only | Fails |
|---|---|
| a holders model with the taken store left out (`shown_to_fail::q7_fails_after_the_trim_a_model_without_the_taken_store_says_lets_the_box_go`) | Q7, after the first trim |
| a kind that makes a box, keeps its number, lets the `HeldBox` go and measures by the number in a second section (`q5_fails_where_a_kind_measures_a_box_by_its_number_after_letting_it_go`) | Q5 |
| a kernel of the check's own that keeps a thing it made, which O11 forbids (`q6_and_q11_fail_where_a_kernel_keeps_a_thing_it_made`) | Q6, then Q11 at the core's drop |
| a `Stamped` that stamps its second section's product with the run before its own (`b1_fails_where_a_kind_stamps_its_second_product_with_another_run`) | B1 |
| records fed by hand: a release before the let-go; two releases; a release on another thread; a teardown before a release, on another thread, or with a box never released (`rules::fed`) | Q1, Q2, Q3, each with its exact breach |

Q1, Q2 and Q3's "on the thread that made it" are shown failing only on records fed by hand. The seats that read the core for this check, and the critic of its design, each looked for a small edit of the core that releases a thing twice, early, or on another thread and is recorded so, and found none: a release is sent only from a `Held`'s drop, once, to the thread the section ran on. Q4 and B2 have no wrong kind: a release that never runs, and a poll that is not owed, are the core's doing, so they are shown on broken copies of the core only.

**Broken copies of the core.** Each row below was applied to `crates/reify-eval-core/src/` as a scratch change on 2026-12-16 or 2026-12-17 (the row for `drop_loose_work` on 2026-12-18, for #11524), a test binary was built from it, the check was run (`released_once::`, under a time limit), and the change was dropped. "Does not end" means the named tests were still running at the limit and the run was stopped. Of the 27 changes, 20 fail a rule, 5 show only as a run that does not end, and 2 pass (the second table).

| Scratch change | Outcome |
|---|---|
| `hand_over` forgets a product no task waits on, instead of dropping it | **Q6** at the close, in the in-flight walk and both bookkeeping walks: the box is still held |
| `serve` drops a release unrun on a live resource | **Q4, Q6, Q3, Q9, Q11** in every walk that lets a box go |
| `serve` runs a release on a dead resource | **Q8** in both dead-resource walks and past the core |
| `serve` does not report a release it skipped on a dead resource | **does not end**: the dead-resource walks, in a drain; past the core, in its wait for the teardown |
| `serve` reports each release twice | **does not end**: the count of pending releases wraps, and the next drain waits for ever |
| `acknowledge_release` never counts down | **does not end**: the first drain after a box is let go |
| `Executor::drain` does not wait while releases are pending | **Q4** in six walks (every order, kept through the referring result, in flight, both bookkeeping walks, two resource types), within seconds |
| `ReleaseHome::send` sends a release without counting it | **Q4 and Q6** where a drain returned before the release ran (which sessions is a matter of timing), then **does not end** |
| `serve` ends its thread at the stop, without waiting for what it made to be released | **Q3, Q9, Q11 and Q6**: past the core, the two gated drops of a core, the reach walk and the test of finding F1 |
| `Resources::drop` always waits for its threads | **does not end**: past the core and the reach walk, in the core's drop |
| `trim::is_kept` lets a result go while one holder beside the store still holds it | **Q7** in the walk of every order ("was let go ..., and the model says the store still hold it"), the walk that keeps the referring result's answer, the dead-resource walk and the reach walk. Applied again at #11996's step-2 commit, where `is_kept` takes the result's key, as `> holders[..] + 1` in its value arm: **Q7** in the same four walks, and no other test of the check failed |
| `prune` drops the index of a snapshot the host still holds | **Q7** in the walk of every order and in the dead-resource walk. Applied again on 2026-12-18 at task/11524's tree, where `prune` asks `Waits::awaits_work_on`: the same two walks fail by Q7 ("was let go ..., and the model says the store, the index of snapshot A, the stored result that refers to it still hold it") |
| `Held::deref` makes no reach check | **Q10** in the reach walk: the box was used outside its reach |
| `refuse_unreached` also refuses a resource of another core in the same reach | **Q10** in the reach walk (never used inside its reach; told a failure, not its volume), and the test of finding F1 fails on its first assertion |
| `Resources::start` sends a section's releases to the core's first resource thread | **does not end**: the walk of two resource types, in a drain |
| `hand_over` gives a product to whatever task is at the node | **B1** in both bookkeeping walks ("run 3 was given the product of its first section stamped run 1"), **B3** in the named session |
| `waiting_on` tells a note or a partial for whatever task is at the node | **B1** in the bookkeeping walk ("told a progress note stamped run 1, and run 1 was not alive during it") |
| `Task::take_poll` always owes a poll | **B2** in the bookkeeping walk ("was told it waited outside the core") |
| `resume_reader` never replies to a body's reading | **B3** wherever a body waits on a read: the core panics at rest |
| `finish` reads an answered node's waits without releasing them | **B3**: the core panics, "a reading is answered once every node it awaits is". Applied again on 2026-12-18 at task/11524's tree, where `finish::released` takes the freed waiters and what the release loosened from `Waits::release`, as `waits.waiters(key)` with nothing loosened: the core panics so in six tests, the in-flight walk and its two named sessions, both bookkeeping walks, and the core dropped with a queued section |
| `ensure` starts a second lookup for a node already in progress | **B4** in the bookkeeping walk: two runs started and one dropped while the demand stood |
| `resources` is no longer the last field of `Executor`, so the resources are stopped before the undelivered products are dropped | **Q11** (with Q9 and Q6) in `a_core_dropped_with_a_product_taken_in_and_undelivered_is_clean_when_the_drop_returns`: the box is released after the drop has returned |
| `prune` never drops an index | **Q6 and Q7** in nine tests: a snapshot the host let go of keeps its boxes held. The test of finding F1 **does not end**: the box it waits to see let go never is. Applied again on 2026-12-18 at task/11524's tree, as `prune` returning before it asks `Waits::awaits_work_on`: the same nine tests fail by Q6 and Q7, and the test of finding F1 does not end |
| `drop_loose_work` withdraws nothing (since #11524; before it, `drop_work_not_awaited`), applied as `drop_loose_work` taking every node of `loose` and withdrawing none | **B3**: the core panics in `prune`, "work on a state keeps its index" (`index::lost`), since a run no demanded path waits on stays in progress on a snapshot whose index goes: in the in-flight walk, `a_queued_section_uses_its_boxes_once_every_request_was_ended`, and `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns`, which then **does not end**. The bookkeeping walk and `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` fail by required counts left at zero: no run is dropped, so no successor starts while a dropped run's section waits, no product is dropped undelivered and no note arrives after a successor started. Applied again on 2026-12-18 after #11524's review's amendment pass, which put `check_loose` at the head of `drop_loose_work`, in the same form, built into a test binary of its own, run on `released_once::` under a limit of twenty minutes and dropped. `check_loose`'s panic now comes first in three tests: the in-flight walk (`a_box_held_in_flight_is_released_once_on_its_kernel_s_thread_and_never_used_after`, where the panic reaches the test), and the bookkeeping walk in both its forms (`products_and_notes_reach_only_the_run_that_started_their_section_and_polls_are_owed` and `a_re_run_is_given_only_its_own_sections_products`, each as **B3**, the core panicked). `a_queued_section_uses_its_boxes_once_every_request_was_ended` still fails by `index::lost`'s panic in `prune`, and `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` still by a required count left at zero. `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns` still does not end (stopped at the limit). The other 39 pass |
| `Intermediates::forget` forgets nothing | **Q6** in the in-flight walk and its named sessions: a partial result that carries boxes keeps them held. **B1** in the bookkeeping walk: "told an intermediate answer stamped run 1, and run 1 was not alive during it" |
| `trim::unkept` removes nothing | **Q6 and Q7** in nine tests: the store never lets go. The test of finding F1 **does not end**, as above |

Two broken copies pass this check, and are caught by named tests elsewhere, which is why "The rules" claims no more of catalogue entry C31 than it does:

| Scratch change | Passes here; caught by |
|---|---|
| `Waits::forget` leaves the waiter in the inverse direction (a stale wait edge) | `last_waiter::a_body_is_dropped_as_it_declares_the_child_its_last_waiter_waited_through`. Applied again on 2026-12-18 at task/11524's tree, where `forget` is `forget_all` of one waiter: this check passes (45 tests), and that test fails (4 bodies where 3), as does `last_waiter::a_dropped_call_wanted_again_runs_its_body_again_and_resolves_its_path_again` |
| `Reruns::deliver` drops a re-run at delivery, so it never receives its section's product | `debug_mode::a_rerun_whose_section_returns_otherwise_is_reported` |

Each row can be made again from its words: the change is one or two lines in the function it names. The exact replacements, the script that builds a test binary for each, and the logs of these runs are also kept on the machine they were made on, outside the repository, in `/home/leo/.claude/spawn-briefs/reify-formal-verification/t10-released-once/variants-run/` (`variants.json`, `build_one.sh`, `run_all.sh`, `collect.py`). Give a variant's run a limit of twenty minutes on a loaded host, or a slow walk reads as one that does not end.

## Reading a failure

A breach prints the walk, the session's moves numbered in words, when the record was read ("after move 7 and the drain that follows it", "at the close, the core dropped", "waited for ..."), each rule broken with its sentence and then `broken:` with the thing, the threads and the places in the order of events, and the whole record. For Q7 it also prints the holders the model says still hold the box. A thing is named by number ("thing 3"); in the toy world a thing is a box.

- **Q4, or Q6 with "let go ... is not released".** A thing was let go and its release did not run: the release was never sent, never counted, or dropped unrun by a live resource. Look at `Held::drop`, `ReleaseHome::send` and the release arm of `resource.rs::serve`.
- **Q6 or Q7 with "is still held".** A holder inside the core did not let go. The moves say which holders the host had let go; the one the change touches is the suspect: an index not pruned, an undelivered product not dropped, an intermediate answer not forgotten, a store that does not trim. A Q7 breach that reads "was let go ..., and the model says ... still hold it" is the other direction: the core let go of something the contract says is kept (a trim that ignores a holder; an index pruned while the host holds its snapshot).
- **Q3 or Q9 with a teardown.** A resource's thread ended, or its resource was dropped, while a thing it made was held or not yet released: `Drop for Resources`, `join_unless_held`, the loop of `serve` after a stop.
- **Q11.** The core's drop returned before everything was released and torn down, with nothing held outside it. Look at the order in which `Executor`'s fields are dropped (`resources` must be last) and at `Drop for Resources`.
- **Q8.** A release ran on a dead resource, or a section asked of one was not told its death.
- **Q10.** The reach check: `Held::deref`, `ResourceMark::refuse_unreached`.
- **Q5.** In a walk of this check it means a section ran after the release of a thing its closure owned, which ownership forbids: suspect the check's own kinds first.
- **B1.** `executor.rs::hand_over` (a product) or `waiting_on` and `take_in` (a note, a partial).
- **B2.** A body was polled when it was owed nothing (`Task::take_poll`, the ready queue).
- **B3.** The core panicked; the message is the executor's own and names the invariant.
- **B4.** A node had two runs, or lost one, while its demand stood (`Executor::ensure`).
- **Q1, Q2.** No broken core the check's authors could write fails these: a release is sent only from a `Held`'s drop, once. If one fails, suspect the test bed (`held_record.rs`, the kernel's notes in `toy.rs`) before the core.

**A test that does not end.**

| Test that hangs | What it means |
|---|---|
| any walk, in a drain | a release was counted and never acknowledged (the count in `ReleaseHome::send`, `acknowledge_release`, the `Released` report of `serve`), or a section never reports |
| `past_its_core_...`, the reach walk, in a core's drop or `into_store` | the drop waits for a thread that a holder outside the core keeps alive (`join_unless_held`) |
| `past_its_core_...`, the reach walk, in a wait on the record | a release or a teardown past the core never came |
| `things_of_two_resource_types_...` | a release was sent to another resource's thread |
| `reach::another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last` | a drain has come to wait for a release on another core's resource. Leo's ruling on decision #12205 asks for the opposite ("Finding F1, held in place"), so read the change that did it before doing what the test printed before the drain |
| a gated walk at a gate move | the walk's model of the kernel's queue and the core disagree about which sections started: a section was not started, or started twice |

**Suspect the check** when the breach names a holder the walk's own setup or model accounts for wrongly (a new host call that lets a holder go; a change to what `selected_store` shares), when a required count is zero (a walk no longer reaches what it is for), or when the T1 walk or the random-sequence test fails with a "T10" breach on a family that this check's own walks pass: the closing sequence there (`Driver::let_go_and_drop`, `Session::trimmed_bare`) assumes the host holds nothing but snapshot values and request handles.

**A failure of the contract or a question?** "What the contract says, and what the check adds" above says which rules are sentences of Part A. Q3's thread clause, Q6, Q7, Q9, Q10 and Q11 are; a failure of one is a defect of the engine. Q4 rests on `drain`, which the contract does not mention; Q8's "skipped and acknowledged", B1 and B2 are the catalogue's. Report a failure of those with the session, and say which sentence it rests on. Where several rules fail together, one rule the contract states is enough: treat the change as a defect. One change can break several rules at once: a drain that returns early fails Q4 in most walks and Q6 at their close.

## When a change is intended

- **A new holder** (a new place in the core that can keep a result alive): put a box in it in a family (the in-flight walk's `Carries` is where a kind holds a box through a reading, a partial, a body and a closure), add a count for "held by" it to that walk's required list, and add a variant under "Shown to fail" that makes the holder never let go. Then Q6 can see it.
- **A new host call that lets a holder go**, or a change to when a holder lets go: add the move to the holders family (`held_by::Move`, the model's `after`), and say in the model what it lets go. Q7 then judges it in every order.
- **A change to what `drain` waits for, or its removal** (ruled on decision #12205; built by leaf α of `docs/prds/geometry-on-the-core.md`): see "Finding F1, held in place".
- **A change to the toy kernel or the record** (`toy.rs`, `held_record.rs`): every append to the record takes the world's one lock, and no code panics while it holds it. Run this check, the snapshot-function walk and the random-sequence test, and compare their printed counts with a run before the change.
- **A second kernel under test**, or a real one: the record's types name no toy type (`held_record::Record<S>`; `two_resources.rs` shows a second resource with a record of its own). Release inside a real kernel is a kernel test, not this check's.
- **A rule that must change**: change its sentence in `Rule::says` or `RunRule::says`, its unit tests in `rules.rs`, and this file together; then run the variants under "Shown to fail" that name the rule.

## Not covered

- **Thread timing.** The interleavings of a holder's drop on one thread with the resource's own thread: a release racing a stop; an answer dropped on a second host thread while the first drives or drops the core. The walks play the host's calls in order on one thread. Whether to walk the interleavings with Loom is a question on gate task #10948, not ruled.
- **The order in which finished sections of two resources are delivered.** It needs the schedule seam that #10948 carries. A second pass of this statement is owed when that is settled.
- **Release inside a real kernel**, and each real kernel's own duty to keep no held thing (O11): kernel tests (#10611).
- **A thing a resource keeps of its own making, or resources keep of one another's in a ring.** Never let go, as contract 5.5 says; shown by a wrong kernel under "Shown to fail", not judged as a fault.
- **A store budget's trimming** (`Budget::with_store_memory`), a view-opener's displaced records, and the cascade from a trimmed result: here the store lets go by `Core::trim` only. Named tests: `tests/eval_core/store_budget.rs`, `trimming.rs`.
- **Holders no family puts a box in:** a constant of a declaration, a value a view supposes, a record of what trials rested on. A view's index holds a box only in the snapshot-function walk's family of a trial that makes a box, where Q1 to Q6 and Q11 are judged and no order of letting go is walked.
- **A box kept beside a failure or an absent result** (`Cx::keep`). Since #11996 a trim keeps such a result only while an entry of an open index was answered from its key, never because another answers with the same content (contract 5.5 as amended under esc-11996-3), so the box goes at the first trim after the last such entry leaves. No family keeps a box beside a result that is not a value. Named test: `trimming::an_absent_answer_a_held_snapshot_shows_keeps_only_the_result_it_was_answered_from`, which counts the live boxes after the trim: the held snapshot's stays, the one only a let-go snapshot was answered from is released.
- **Q4 for a thing another core's resource made** (finding F1), until leaf α of `docs/prds/geometry-on-the-core.md` gives the wait for releases to the program.
- **The rest of catalogue entry C31**, as "The rules" says: an index entry written once; the wait relation well formed; a reading replied to exactly once. Two broken copies of the core that break them pass every rule here and are caught by named tests elsewhere ("Shown to fail").
- **A use outside the reach through a copy.** Only a read through the `Held` on a resource thread of the thing's type is checked, as contract 5.5 says; a number copied out of a `Held` is not.
- **Growth.** How the cost of releasing grows with the number of things: the crate's growth tests.
