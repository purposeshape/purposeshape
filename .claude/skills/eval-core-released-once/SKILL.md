---
name: eval-core-released-once
description: "Check a change to how the new evaluation core (crates/reify-eval-core) holds, releases and hands on what a result keeps inside a resource, against its promise that what is held is released once, on its resource's thread, after its last holder lets go, and is never used after. Use when a change touches a file listed in its coverage record (coverage.toml beside this skill: the holding, release, resource, reach and section code of crates/reify-eval-core/src, what of the executor, tasks, store, trimming and indexes lets a holder go or hands a section's product on, and the toy kernel, the record and the closing sequences of the test bed; tests/infra/test_skill_coverage_records.sh fails until the record is re-confirmed) or tests/eval_core/released_once/; when that test or a 'T10' breach in the snapshot-function walk or the random-sequence test fails; or when asked whether the core can leak a kernel's shapes over a long session, release one twice or on the wrong thread, use one after its release or outside its reach, or give a section's product to a run that did not start it. NOT for: which answers a host is told (use eval-core-snapshot-function), where a stored result is found (use eval-core-store-validity), which bodies run (use eval-core-no-extra-work), the order of trimming or a store budget's arithmetic (tests/eval_core/store_budget.rs), release inside a real geometry kernel, the old engine (crates/reify-eval), or the instance layer."
---

# What is held is released once, where it must be, and never used after (the evaluation core)

**The property.** What a result holds inside a resource is released once, on that resource's thread, after its last holder lets go; it is used only on a resource that reaches it, and never after its release. A section's product, and its notes, reach only the run that started the section. (Contract 5.5, 2.5, O10, O11; statement T10 of the model-checking catalogue, entries C34 and C31.)

**The harm when it breaks.** A kernel leaks until a long session runs out of memory, or a section uses a freed or foreign shape: another box's volume with the toy kernel, undefined behaviour with a real one.

A **resource** is an outside thing that lives alone on a thread of its own (`Core::add_resource`), such as a geometry kernel. A **section** is a body's exclusive call onto it (`cx.exclusive`). A **held thing** is something a section made inside the resource and wrapped with `Section::hold`: dropping its last `Held`, anywhere, queues its **release** on the resource's thread. **To let go** is for a holder to drop what it holds. A **reach** is the set of resources, each on its own core, that may use one another's held things. The **toy kernel** is the test bed's stand-in for a geometry kernel (`tests/eval_core/toy.rs`); it makes numbered boxes.

The check is a bounded exhaustive enumeration on the real crate through its public interface, judged by a record the toy kernel keeps. It is not a model and not a proof: a pass covers the designs, moves and bounds below and nothing else. It enumerates orders of the host's calls because those decide what the core holds: every body runs on the calling thread, and a finished section is delivered only by `wait`, `run` or `drain`. The crate has no `unsafe` block, so that a thing is released at most once, and not while a `Held` of it exists, follows from ownership; what can go wrong is a holder that never lets go, a release nobody waits for, a release or a teardown in the wrong place, and a product handed to the wrong run. No verifier that runs on Rust is installed on this host, and a hand model of built code would only show that the model is right.

**What it cannot enumerate: thread timing.** A release runs on its resource's thread when that thread gets to it. The walk plays every order of the host's calls, not every interleaving of the host's thread with a resource's. So the check asserts what must hold at every instant after every step, and what must hold once `Core::drain` or a core's drop has returned or the record shows a thing happened; it asserts on no clock. Whether the core may carry a `cfg(loom)` switch so that those interleavings can be walked is a question put to Leo on gate task #10948 and not ruled. The order in which finished sections of two resources are delivered waits on the same task.

**Shared files.** A file can be in the coverage records of several skills (`.claude/skills/*/coverage.toml`), and the gate names every record that lists a changed file. For a change to one, follow each skill the gate names.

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
- **Q7, held exactly while a named holder holds it.** In the holders family only: after every move and the drain that follows it, the box is held if and only if the family's model (`held_by.rs`) says a holder still holds it. The model is contract 5.5's list, written by hand for one design: the store, until a trim that finds no other holder (a trim repeats until it removes nothing); the index of each snapshot that answered the node, until the first pruning call made while the host holds no value of the snapshot and no live request is on it; an answer the host keeps; the events not yet taken; a store the host took; a stored result that refers to it, while that result is itself held. Since #12070 a snapshot's index can also hold one remembered result (`kept_set::Remembered`: the kept set a narrowed first request on an edit of that snapshot took over, kept for a later sibling with the same demand). While it holds for its index it holds only what that index's kept entries hold, so it adds no holder while it holds; it is let go at a trim or a store budget's check once it no longer holds (`Indexes::trim_keepers`), by a racing first request that replaces it, by the one-step end of its snapshot's last request, and with its index. The holders family never makes one: both its snapshots are asked every path, so B's first request covers what A keeps and remembers nothing, and the model names no such holder.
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

**Ruled on 2026-12-17** (decision #12205). Leo asked whether a drain should wait for a release at all, was told that only the core's own tests call `drain` and that kernel memory, shutdown and answers do not rest on the wait, and chose: `drain` promises nothing about releases, and the settled moment a test needs is given by whatever owns the resource, on that resource's own count. `docs/prds/geometry-on-the-core.md` carries it (ruling R-D, 5.2 rule 7, decision D28). Its leaf α removes the per-core count of pending releases, `Report::Released` and `Core::drain` itself, which without that wait does what `run` does, and gives a wait on the program that owns the resources. The ruling changed no code and no doc comment. What is built is that a drain waits for the releases queued to a resource of its own core; `docs/prds/evaluation-core.md` says so beside its host listing. The docs of `Core::drain` and `Core::trim` in `src/host.rs` still read as they did, "`drain` waits for it", until leaf α rewrites them: `host.rs` is listed in several skills' coverage records (`.claude/skills/*/coverage.toml`), and the gate names each of them on any change to it, a comment included.

When leaf α lands, this check moves in the same change, as the plan's leaf says: "after a drain" becomes "after `run` and the program's wait for releases" wherever a rule or a walk says it; Q4 is then judged for every thing, whichever core's section made it; the test below is removed; and the rows under "Shown to fail" about the count of pending releases and its acknowledgement lose their subject and are made again against the wait.

Until then:

- Q4 is judged for a core's own things only, and the reach family waits on the record wherever B let go last.
- `reach::another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last` holds A's release at a point of the toy kernel's (`toy::ungated_holding_releases_in`) until B's drain has returned, and asserts the release had not run. It passes today. **On a core whose drain waits, this test does not end**: it prints, before the drain, what that means and what to change (judge Q4 for another core's things in the reach walk, and turn the test into that rule). The ruling asks no drain to wait for that release, so a change that makes this test hang has done something nobody asked for: read it before following what the test printed.

## Coverage record

The files the check describes, source and test bed, each with its blob id and what of it the check reads, are in `coverage.toml` beside this file, the one home of that list. `tests/infra/test_skill_coverage_records.sh`, a merge-gate member, fails while any listed file's `git hash-object` differs from its recorded blob, naming the file, how to read its change, and this skill. The last re-confirmation is the last commit that changed the record, `git log -1 --format='%h %ad %s' --date=short -- .claude/skills/eval-core-released-once/coverage.toml`, whose message carries the evidence; that commit is the sync commit `/maintain-formal-verification-skill` asks for. Confirmations made before the record took this form are in this file's history (`git log -p -- .claude/skills/eval-core-released-once/SKILL.md`).

### Re-confirming the record

Follow the eight steps of "RE-CONFIRMING A RECORD" in the docstring of `tests/infra/test_skill_coverage_records.py`, the one home of what every skill's re-confirmation shares, what a reviewer asks for and what the gate does not do among it. This skill's own parts of those steps:

- **Step 3, the check.** Run the three commands under "Run it": `released_once::` under its time limit, the snapshot-function walk (`snapshot_function`) and the random-sequence test (`sequences::g0`). See every walk pass with each count it requires above zero (a walk fails itself on a zero count), and no "T10" breach in the other two.
- **Step 4, the reading.** A test-bed entry is re-confirmed the same way as a source entry, by reading what changed in what the check reads of it; "When a change is intended" still governs a change to `toy.rs` or `held_record.rs`.
- **Step 5, the variants.** Re-apply each changed rule's broken copies from "Shown to fail" and run `released_once::` under a limit. A new holder, a new host call that lets a holder go, or a rule that must change is what "When a change is intended" covers.
- **Step 8, the evidence.** Each command's `test result` line and per-walk lines.
- **The cost the gate leaves to the task.** A rebuild and, for the check alone, about 100 CPU-seconds and 2 to 4.5 minutes of wall time at load.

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
| `Executor::drain` does not wait while releases are pending | **Q4** in six walks (every order, kept through the referring result, in flight, both bookkeeping walks, two resource types), within seconds Applied again on 2026-12-30 at #10575's step-17 tree, where `deliver_one` is split into `deliver_finished` and `await_report`: eight walks fail by Q4 |
| `ReleaseHome::send` sends a release without counting it | **Q4 and Q6** where a drain returned before the release ran (which sessions is a matter of timing), then **does not end** |
| `serve` ends its thread at the stop, without waiting for what it made to be released | **Q3, Q9, Q11 and Q6**: past the core, the two gated drops of a core, the reach walk and the test of finding F1 |
| `Resources::drop` always waits for its threads | **does not end**: past the core and the reach walk, in the core's drop |
| `trim::is_kept` lets a result go while one holder beside the store still holds it | **Q7** in the walk of every order ("was let go ..., and the model says the store still hold it"), the walk that keeps the referring result's answer, the dead-resource walk and the reach walk. Applied again at #11996's step-2 commit, where `is_kept` takes the result's key, as `> holders[..] + 1` in its value arm: **Q7** in the same four walks, and no other test of the check failed |
| `prune` drops the index of a snapshot the host still holds | **Q7** in the walk of every order and in the dead-resource walk. Applied again on 2026-12-18 at task/11524's tree, where `prune` asks `Waits::awaits_work_on`: the same two walks fail by Q7 ("was let go ..., and the model says the store, the index of snapshot A, the stored result that refers to it still hold it"). Applied again on 2026-12-22 at task/11524's tree after that day's merge of main (its commit "Merge main into task/11524", crate tree `d46a6309340`), in one scratch build that turns each variant on by an environment variable, under a 20-minute limit: the same two walks fail by Q7, and the other 43 tests pass |
| `Held::deref` makes no reach check | **Q10** in the reach walk: the box was used outside its reach |
| `refuse_unreached` also refuses a resource of another core in the same reach | **Q10** in the reach walk (never used inside its reach; told a failure, not its volume), and the test of finding F1 fails on its first assertion |
| `Resources::start` sends a section's releases to the core's first resource thread | **does not end**: the walk of two resource types, in a drain |
| `hand_over` gives a product to whatever task is at the node | **B1** in both bookkeeping walks ("run 3 was given the product of its first section stamped run 1"), **B3** in the named session |
| `waiting_on` tells a note or a partial for whatever task is at the node | **B1** in the bookkeeping walk ("told a progress note stamped run 1, and run 1 was not alive during it") |
| `Task::take_poll` always owes a poll | **B2** in the bookkeeping walk ("was told it waited outside the core") |
| `resume_reader` never replies to a body's reading | **B3** wherever a body waits on a read: the core panics at rest |
| `finish` reads an answered node's waits without releasing them | **B3**: the core panics, "a reading is answered once every node it awaits is". Applied again on 2026-12-18 at task/11524's tree, where `finish::released` takes the freed waiters and what the release loosened from `Waits::release`, as `waits.waiters(key)` with nothing loosened: the core panics so in six tests, the in-flight walk and its two named sessions, both bookkeeping walks, and the core dropped with a queued section. Applied again on 2026-12-22 at task/11524's tree after that day's merge of main (its commit "Merge main into task/11524", crate tree `d46a6309340`), in one scratch build that turns each variant on by an environment variable, under a 20-minute limit, where `released` hands what it loosened to `loose` through `hand_in`: the core panics so in the same six tests, and the other 39 pass |
| `ensure` starts a second lookup for a node already in progress | **B4** in the bookkeeping walk: two runs started and one dropped while the demand stood |
| `resources` is no longer the last field of `Executor`, so the resources are stopped before the undelivered products are dropped | **Q11** (with Q9 and Q6) in `a_core_dropped_with_a_product_taken_in_and_undelivered_is_clean_when_the_drop_returns`: the box is released after the drop has returned |
| `prune` never drops an index | **Q6 and Q7** in nine tests: a snapshot the host let go of keeps its boxes held. The test of finding F1 **does not end**: the box it waits to see let go never is. Applied again on 2026-12-18 at task/11524's tree, as `prune` returning before it asks `Waits::awaits_work_on`: the same nine tests fail by Q6 and Q7, and the test of finding F1 does not end. Applied again on 2026-12-22 at task/11524's tree after that day's merge of main (its commit "Merge main into task/11524", crate tree `d46a6309340`), in one scratch build that turns each variant on by an environment variable, under a 20-minute limit: the same nine tests fail, and the test of finding F1 does not end (the run was stopped at the limit, rc 124, so the nine breaches were not printed) |
| `drop_loose_work` withdraws nothing (since #11524; before it, `drop_work_not_awaited`), applied as `drop_loose_work` taking every node of `loose` and withdrawing none | **B3**: the core panics in `prune`, "work on a state keeps its index" (`index::lost`), since a run no demanded path waits on stays in progress on a snapshot whose index goes: in the in-flight walk, `a_queued_section_uses_its_boxes_once_every_request_was_ended`, and `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns`, which then **does not end**. The bookkeeping walk and `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` fail by required counts left at zero: no run is dropped, so no successor starts while a dropped run's section waits, no product is dropped undelivered and no note arrives after a successor started. Applied again on 2026-12-18 after #11524's review's amendment pass, which put `check_loose` at the head of `drop_loose_work`, in the same form, built into a test binary of its own, run on `released_once::` under a limit of twenty minutes and dropped. `check_loose`'s panic now comes first in three tests: the in-flight walk (`a_box_held_in_flight_is_released_once_on_its_kernel_s_thread_and_never_used_after`, where the panic reaches the test), and the bookkeeping walk in both its forms (`products_and_notes_reach_only_the_run_that_started_their_section_and_polls_are_owed` and `a_re_run_is_given_only_its_own_sections_products`, each as **B3**, the core panicked). `a_queued_section_uses_its_boxes_once_every_request_was_ended` still fails by `index::lost`'s panic in `prune`, and `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` still by a required count left at zero. `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns` still does not end (stopped at the limit). The other 39 pass. Applied again on 2026-12-22 at task/11524's tree after that day's merge of main (its commit "Merge main into task/11524", crate tree `d46a6309340`), in one scratch build that turns each variant on by an environment variable, under a 20-minute limit, where `drop_loose_work` takes in only what `hand_in` lets into `loose`: the same five fail the same ways, three first by `check_loose`'s panic, `a_queued_section_uses_its_boxes_once_every_request_was_ended` by `index::lost` in `prune` and `a_run_started_while_its_predecessor_s_second_section_waits_is_given_only_its_own_products` by its required count left at zero; `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns` does not end (stopped at the limit, then left out of a second run with `--nocapture` that read the breaches); the other 39 pass Applied again by #11515 on 2026-12-26, in the same form, run on `released_once::` (45 tests): six fail. `a_core_dropped_with_a_queued_section_its_boxes_last_holder_is_clean_when_the_drop_returns` does not end (stopped by hand once every other test had ended, and left out of a second run). `a_queued_section_uses_its_boxes_once_every_request_was_ended` fails by B3, the core's panic in `prune` ("work on a state keeps its index"). Three fail by `check_loose`'s panic, and the successor walk by its count "successors started while a dropped run's second section waited" left at zero. Applied again by #11941 on 2026-12-27, after its change to `drop_loose_work` (a drop's cause, and the key a withdrawn body's running section was asked at remembered before `Task::abandon`), in the same form, run on `released_once::` under a limit with the test that does not end skipped: 39 pass and five fail as before, three by `check_loose`'s panic, `a_queued_section_uses_its_boxes_once_every_request_was_ended` by `index::lost` in `prune` (B3), and the successor walk by the same count left at zero Applied again on 2026-12-30 at #10575's step-17 tree: four walks fail and the run does not end, at a limit of 420 s |
| `Intermediates::forget` forgets nothing | **Q6** in the in-flight walk and its named sessions: a partial result that carries boxes keeps them held. **B1** in the bookkeeping walk: "told an intermediate answer stamped run 1, and run 1 was not alive during it" |
| `trim::unkept` removes nothing | **Q6 and Q7** in nine tests: the store never lets go. The test of finding F1 **does not end**, as above |

#12077 changed `serve`, which now runs the make first and sends back the outside engine it states (none where it panicked) before it serves any job, and `Resources::add`, which waits for that; the loop that serves sections, releases and the stop is unchanged. The five `serve` rows above were applied again on 2026-12-24 at #12077's step-11 commit, "docs(eval-core): the contract's words for an outside engine's version in the key, PROPOSED, pending Leo's ruling (step-11)", in one scratch build that turns each variant on by an environment variable, each run under a 20-minute limit: dropping a release unrun on a live resource fails 17 tests, by **Q4, Q6, Q3, Q9 and Q11**; running a release on a dead resource fails 3, by **Q8** (both dead-resource walks and past the core); ending the thread at the stop fails 6, by **Q3, Q9, Q11 and Q6** (past the core, the two gated drops of a core, the reach walk, the test of finding F1, and `shown_to_fail::q6_and_q11_fail_where_a_kernel_keeps_a_thing_it_made`, whose expected breach is no longer the one it reads); not reporting a release skipped on a dead resource, and reporting each release twice, each **does not end** (rc 124 at the limit). The first leaves the two dead-resource walks running, in a drain, while past the core now ends; the second leaves 12 tests running, among them the walk of every order, the in-flight walk and both bookkeeping walks, and fails the walk of two resource types before the limit (the run was stopped, so its breach was not printed). None of the five touches the make or the engine it sends, so no row is new

Three broken copies pass this check, and are caught by named tests elsewhere, which is why "The rules" claims no more of catalogue entry C31 than it does:

| Scratch change | Passes here; caught by |
|---|---|
| `Waits::forget` leaves the waiter in the inverse direction (a stale wait edge) | `last_waiter::a_body_is_dropped_as_it_declares_the_child_its_last_waiter_waited_through`. Applied again on 2026-12-18 at task/11524's tree, where `forget` is `forget_all` of one waiter: this check passes (45 tests), and that test fails (4 bodies where 3), as does `last_waiter::a_dropped_call_wanted_again_runs_its_body_again_and_resolves_its_path_again`. Applied again on 2026-12-22 at task/11524's tree after that day's merge of main (its commit "Merge main into task/11524", crate tree `d46a6309340`), in one scratch build that turns each variant on by an environment variable, under a 20-minute limit, where what `forget` loosened goes to `loose` through `hand_in`: this check passes (45 tests), and the same two tests of `last_waiter` fail |
| `Reruns::deliver` drops a re-run at delivery, so it never receives its section's product | `debug_mode::a_rerun_whose_section_returns_otherwise_is_reported`, and since #11889 `tolerance_check::a_result_given_again_by_a_kind_with_a_section_is_reported_after_its_section_runs_again`. Applied again on 2026-12-24 on #11889's branch with main `33b4aec90f6` merged in: this check passes (45 tests), and those two are the only tests of `debug_mode::`, `tolerance_check::` and `determinism::` to fail (32 of 34 passing) |
| `Indexes::trim_keepers` lets go no remembered result that no longer holds (#12070; applied on 2026-12-23 at task/12070's step-15 tree, in a scratch build of the `eval_core` test binary made outside the repository that turns variants on by an environment variable, and dropped: `released_once::` passed, 45 tests) | `narrowing::a_trim_removes_what_only_a_remembered_result_that_no_longer_holds_held` (the old x0 and A not trimmed) and `narrowing::a_store_budget_is_met_by_trimming_what_only_a_stale_remembered_result_held` (C's request ended for its store budget). No family here makes a remembered result ("Not covered") |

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

- **Thread timing.** The interleavings of a holder's drop on one thread with the resource's own thread: a release racing a stop; an answer dropped on a second host thread while the first drives or drops the core. The walks play the host's calls in order on one thread. Leo ruled on 2026-12-30 (esc-10948-1) that Loom walks them, once #12293 has moved the resource threads: gate #12252 carries it for this statement, and gate #13226 for "everything demanded is eventually answered or reported".
- **The order in which finished sections of two resources are delivered.** The seam exists since gate #10948: `eval-core-eventually-answered` holds the sections of two resources of its own back and lets them finish in a chosen order (`tests/eval_core/eventually_answered/held_sections.rs`), and holds answers and rest, not releases. The second pass of this statement over those orders is gate #12252's.
- **Release inside a real kernel**, and each real kernel's own duty to keep no held thing (O11): kernel tests (#10611).
- **A thing a resource keeps of its own making, or resources keep of one another's in a ring.** Never let go, as contract 5.5 says; shown by a wrong kernel under "Shown to fail", not judged as a fault.
- **A store budget's trimming** (`Budget::with_store_memory`) and the cascade from a trimmed result: here the store lets go by `Core::trim` only. A view-opener's records are no longer displaced (#11997, Leo's ruling of 2026-12-17 on esc-11997-3): a record leaves only with its result, at a trim. Named tests: `tests/eval_core/store_budget.rs`, `trimming.rs`.
- **A remembered result that no longer holds for its index** (#12070), the last holder of a value its index no longer holds until the next trim or store budget's check lets it go: no family makes a narrowed first request, so no walk here reaches one. Named tests: `narrowing::a_trim_removes_what_only_a_remembered_result_that_no_longer_holds_held` and `narrowing::a_store_budget_is_met_by_trimming_what_only_a_stale_remembered_result_held`.
- **Holders no family puts a box in:** a constant of a declaration, a value a view supposes, a record of what trials rested on. A view's index holds a box only in the snapshot-function walk's family of a trial that makes a box, where Q1 to Q6 and Q11 are judged and no order of letting go is walked.
- **A box kept beside a failure or an absent result** (`Cx::keep`). Since #11996 a trim keeps such a result only while an entry of an open index was answered from its key, never because another answers with the same content (contract 5.5 as amended under esc-11996-3), so the box goes at the first trim after the last such entry leaves. No family keeps a box beside a result that is not a value. Named test: `trimming::an_absent_answer_a_held_snapshot_shows_keeps_only_the_result_it_was_answered_from`, which counts the live boxes after the trim: the held snapshot's stays, the one only a let-go snapshot was answered from is released.
- **Q4 for a thing another core's resource made** (finding F1), until leaf α of `docs/prds/geometry-on-the-core.md` gives the wait for releases to the program.
- **The rest of catalogue entry C31**, as "The rules" says: an index entry written once; the wait relation well formed; a reading replied to exactly once. Two broken copies of the core that break them pass every rule here and are caught by named tests elsewhere ("Shown to fail").
- **A use outside the reach through a copy.** Only a read through the `Held` on a resource thread of the thing's type is checked, as contract 5.5 says; a number copied out of a `Held` is not.
- **Growth.** How the cost of releasing grows with the number of things: the crate's growth tests.
