---
name: eval-core-eventually-answered
description: "Check a change to how the new evaluation core (crates/reify-eval-core) takes ready work, makes nodes wait on one another, finds and answers rings of waits, delivers sections, ends requests and confirms what an edited snapshot inherits, against its promise that everything demanded is eventually answered or reported: under every order ready work and finished sections can be taken in, each demanded path is told a final answer or an error within a bounded number of rounds, and which paths answer \"cycle\" is the same from every entry. Use when a change touches a file listed in its coverage record (coverage.toml beside this skill: the ready queue and its schedule, the executor's turn, the wait relation, the search for rings, joins, sections in flight, requests and their budgets, and the walk of inherited entries, of crates/reify-eval-core/src; tests/infra/test_skill_coverage_records.sh fails until the record is re-confirmed) or tests/eval_core/eventually_answered/; when that test fails; or when asked whether a request can hang, whether an answer can depend on the order ready work is taken in or on what was asked first, or whether a ring of waits is always answered. NOT for: the timing of the core's resource threads (gate #13226), which answer is right for a design (use eval-core-snapshot-function, and the random sequences against the reference), which bodies run or run twice (use eval-core-no-extra-work), what is released and where (use eval-core-released-once), a stored result found where it should not be (use eval-core-store-validity), the solver, the instance layer, or the old engine (crates/reify-eval)."
---

# Everything demanded is eventually answered or reported (the evaluation core)

**The property.** For every design, every demand held stable and every order in which ready work and finished sections can be taken: each demanded path is told a final answer, or pending with a failure, or its request is ended with an error, within a bounded number of rounds; and what each path answers, "cycle" among it, is the same from every entry.

**The harm when it breaks.** A request hangs: the GUI shows nothing for a path, and no error explains it.

It is statement T4 of the model-checking catalogue (`/home/leo/.claude/spawn-briefs/reify-model-checking-properties/catalogue.md`), with its entries C11 (which paths answer "cycle" does not depend on the route), C12 (at rest nothing is waited for, and rest is reached) and the black-box half of C27 (after any drop, a later demand of the same paths is answered as a fresh core answers it).

The check is a bounded exhaustive test of the real crate, with toy kinds, through its public interface. It is not a model and not a proof: a pass covers the families, the ways of asking and the extents below, and nothing else. The gate that asked for it (#10948) left the tool to choose between every schedule of the real crate at a small bound and a model of the wait rules compared against the crate. The first was chosen: once a test can choose which ready work a turn takes (the hook below), the real crate's orders can be walked by replay, so a model would be a second thing to keep true to the code, and would need this same comparison to be trusted. No verifier that runs on Rust is installed on this host.

The walk takes EVERY order, one that passes over a ready entry for as long as it can among them, where the promise is of every fair one. So it holds more than the statement asks, and a run that fails only where a ready entry is starved breaks the stronger statement and not the promise ("Reading a failure").

## What the check found on main

On 2026-12-30, on main `c91bb33e4b8` and `d97578d9a0b`, the check found three faults. Fault 2 is fixed, by #13236, and fault 3, by #13239; fault 1 is open. An open fault is held by families whose gate tests are `#[ignore]`d citing its fix task, and a fix turns those tests on.

**1. Which paths answer "cycle" depends on what was asked first, and on the order ready work is taken in (#13233).** Three members of a scope R: r reads itself; a reads itself and e in one read; e reads r, goes on when that fails, and then reads a. Asked for e alone, e answers "cycle". Asked for a first, or for a and e in one request, e gives its own answer to a failed read. With a's ring made of two cells, the answer turns on the order of ready work within one request. With two solves alike it happens with ordinary cells: e is told "blocked" in one request with the others and "cycle" alone. The cause, as read: at a rest `Executor::break_rings` answers every ring of bodies `cycle::rings_at_rest` gives, one that still waits on unfinished work outside itself included, so that work finds the ring already answered where it would have joined it. Contract 7.7 says that whether there is a cycle "does not depend on what is stored, on what was asked for before, or on where the ring was entered". Families `a_reader_that_goes_on_past_a_ring_to_join_another`, `a_reader_that_goes_on_past_a_ring_to_join_one_of_two` (`families/rings.rs`) and `a_reader_of_a_solve_that_joins_a_ring` (`families/solves.rs`); three tests of `gate.rs`.

**2. Fixed by #13236: the core panicked where a lookup checking a stored solve was made to miss and a ring in the view it checked in was answered at one rest.** A solve s is stored; on a core built on that store, a snapshot puts s on a ring through its own constraint, and a guard on itself, x, stands in the view s's record is checked in. Asked for s alone, in the core's own order, the core panicked: "work on a state keeps its index". `break_rings` made the lookup miss first, which closes the view, and then asked for the level of x in that view. What each node of a ring of bodies answers is now worked out as the rings are judged (`Executor::cycle_answers`), before any lookup is made to miss. Family `a_checked_solve_beside_a_ring_in_its_check` (`families/stored.rs`), walked in every order by one test of `gate.rs`, holds it, and break `r1` of "Shown to fail" puts the fault back. The walk reaches the case only while a rest answers x's ring although the lookup's ring still waits on it: a scratch build counted at least 512 nodes of rings whose view had closed by the time they were answered. Under the rule #13233 suggests, that a rest acts only on the rings that wait on nothing outside themselves, a scratch build walked this family in 170 orders in place of 740 and met no such node: a fix of that shape leaves `r1` nothing to break in this walk.

**3. Fixed by #13239: the core panicked where a kept call left the index while it was being re-checked after an edit.** A call p with one child is kept; an edit changes an input nothing reads; on the edited snapshot a request for p has a time budget that runs out at its second reading, and a second request asks for a reader of p. One turn, in the core's own order, panicked: "a child is declared again from its declarer's inherited entry". The call lost its last keeper and left the index, its re-check went on, and `Executor::redeclare` looked for the entry that was gone. The same happened with no budget where a reader turned away from the call while the call's re-check waited on a section. The child is now declared from the entry the re-check holds (`Confirming::inherited`), whether or not the index still keeps it. Such a re-check goes on as any other does (contract 4.4, 10): for a demanded path that waits on it, or, where it is the entry whose turn it is, as far as its cheap part. An entry it confirms is filed again, and any other re-check is dropped at the next drop. Families `a_kept_call_and_its_child`, walked with a request ended in every order, and `a_call_let_go_while_it_is_checked` (`families/edited.rs`), one test of `gate_edited.rs` each, hold it, and break `r2` of "Shown to fail" puts the fault back. The walks say nothing of what runs: `inherited_children::a_kept_call_its_reader_leaves_while_it_is_re_checked_takes_no_costly_step` holds that such a call, which nobody waits for, is checked on, runs as far as its cheap part and starts no section.

Until its fix lands, the three tests ignored for fault 1 fail when run with `-- --ignored`, each as its reason says. Whoever lands the fix removes the `#[ignore]`s that cite it, runs the check, and brings this section up to date.

## Run it

```
cargo test -p reify-eval-core --test eval_core eventually_answered:: -- --nocapture
```

About 106 s of wall time and 125 CPU-seconds after the build, in the dev profile at a load average near 160 (2026-12-31): 85 tests, and three ignored for the open fault above. The walks over sections take most of the wall time, since each order waits on the resources' threads. `cargo` is the trampoline on PATH (see `CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line for each walk: the family, the paths asked, how, the extent, and what the walk reached. The filter also runs the unit tests of the harness itself (`choices.rs`, `transcript.rs`).

The wider walk is `eventually_answered_wider`: the families whose gate walk is cut short, walked further. Its tests are `#[ignore]`d, so the gate skips them, and the offline deep-test lane runs them in release after merges (an atom of its heavy filterset in `scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`). Run them by hand for a change to the covered code that you want checked harder:

```
cargo test --release -p reify-eval-core --test eval_core eventually_answered_wider -- --ignored --nocapture
```

In release at a load average of 73 to 177, each in a process of its own through cargo, six at a time, thirty-one of the thirty-two tests took 1.2 to 90.8 CPU-seconds and at most 165 s of wall time each, 765 CPU-seconds in all, against the heavy tier's per-test ceiling of 2160 s (2026-12-30). The thirty-second, the call let go of while it is checked, was added by #13239: 17 CPU-seconds and 53 s of wall time with no other test of the task running, at a load average of 112 to 115, and 508 s beside a build of the crate, at 243 to 258 (2026-12-31). It draws five orders of each case, not fifty, because of its orders of three departures: there are 12516 of them, and they take nearly all of that time. The walks whose gate tests are ignored for a fix have no wider test.

## The hook it rests on

`reify_eval_core::Schedule` (`src/schedule.rs`), given to a core through `Builder::schedule` (Leo's ruling of 2026-12-30 on esc-10948-1). A core built with one asks it, each time a turn takes a ready entry, which to take: `take` is given the rank of each entry ready, in the order a core built without a schedule takes them, so that 0 is that core's own choice; and it tells it each time a turn comes for ready work and finds none (`nothing_ready`). The choice is made in `ReadyQueue::pop` (`src/ready.rs`). A core built without a schedule asks nothing and behaves as before.

What the hook does not do, by design. A turn still steps until nothing is ready, so a host cannot act between two steps of a turn. A finished section is still delivered only by `Core::wait`, `run` or `drain`, the earliest reported first: the check chooses the order of delivery from the test's side, by holding the sections of two resources of its own and letting one finish at a time (`held_sections.rs`). An entry of `ready` does not say which node it is for, and a node can have more than one entry, a stale one among them: taking a stale entry is a step that does nothing.

## What it does

Code: `crates/reify-eval-core/tests/eval_core/eventually_answered/`; `mod.rs` gives the layout.

**A family** (`family.rs`, `families.rs`, `families/`) is one small design of toy kinds, the paths asked, and for each asked path the answer the design gives there. It may also say: which paths are asked at a higher priority; that its nodes run sections on the check's two held resources; what an earlier core was asked, whose store the walked core is built on; and an edit, with what is asked before it.

**A run** (`drive.rs`) builds a fresh core with the walk's schedule, makes the family's requests, and drives the core to rest as a host does: `turn`, and while sections run, let one held section finish and `wait`. For a family with an edit it asks before the edit, rests, leaves that request live, edits, and asks on the edited snapshot.

**What every run is held to:**

1. **Rest is reached.** The run comes to `Turn::Idle` within a bound on its rounds, a round being one time a turn comes for ready work (`Schedule::take` or `nothing_ready`), and on its waits. The bound is ten times what the same requests took in the core's own order, and ten more. A run past it fails as an assertion with its choices, not as a hang. At idle the ledger of held sections must be empty and agree with the core's count.
2. **What each request is told, in order** (`transcript.rs`; contract 9 and `Event`'s doc). Every event names a request of the run and its snapshot. At one path a request is told its final answer; or that the path is pending; or that, and then the final answer; and nothing after. Nothing is told to a request the core has ended. The core ends a request only by the budget it was given, and only while it is owed an answer. No intermediate answer and no note of progress is told: no kind of the walks publishes either. At rest every live request has been told at each path it demands.
3. **The answer is the one the design gives** (`judge.rs`). What a request is told last at a path is what the family states for it, and a fresh core built without a schedule, on an empty store, asked for that one path alone on a snapshot made from the inputs, is held to the same statement first. That one rule holds "the same under every order", "the same from every entry", "the same whether the store is empty or holds earlier results" and, for an edited snapshot, "the same as afresh".
4. **A run is a function of its choices** (`choices.rs`). A run that follows the choices of an earlier one meets the same number of options at each. If not, something other than the schedule decided the run, and the walk fails saying so.

**The orders** (`choices.rs`). One run's choices are a list: at each, how many options there were and which was taken, the choices among ready entries and among resources with a section in flight in the order they came up. The walk runs a case again and again depth first, each run following one before it up to one choice, taking the next option there and the first from then on. The schedule is offered the entries of the highest rank ready, which with one priority is every entry; one family is also walked with every entry offered whatever its rank. A walk's extent is every order; or every order that takes another option than the first at most k times ("orders near the core's own"); or n drawn orders. A test whose extent is cut short says so in its name, and each printed line names its extent.

**The ways of asking** (`family.rs`, `walk.rs`), each over every order of the asked paths: together in one request; apart, one request for each path, all opened before any turn; in turn, each run to rest before the next is opened and left live; and, for a family with sections, each opened at the next turn, so that later requests arrive while sections are in flight. Every case ends with one more request for every path, at rest. A family with an edit is asked every way on the edited snapshot, with the older snapshot held or let go and its request live or ended.

**A request ended at every round** (`ended.rs`, `allowance.rs`). A request with a time budget on a clock that advances one tick at each reading, or with a paths budget, for each budget from none up to the first that ends the request in no order; alone, or beside a request that nothing ends; and then its paths asked again, at rest or at once, while what its end dropped may still have a section in flight. The other request must be told everything, the ended one only what its transcript allows, and the paths asked again must be answered as the family states: what a drop leaves behind must strand no later demand.

**What a walk must reach** (`reached.rs`, `gate_walk.rs`). Each walk prints its counts and fails where one it is there for is zero: orders with a real choice; runs told "cycle", told pending, or told "cycle" by a request that had waited for a section; sections delivered out of turn; work of two priorities ready at once; requests ended by time, by paths, after their work had begun, and with a section in flight; and, for a family with an edit, a request that waited for what its snapshot inherited to be confirmed. Joins and lookups that miss cannot be counted from outside the crate: the rows of "Shown to fail" are the evidence that the families reach them.

## Families and what each is for

Each family's doc, in the file named, says what it is there to reach; this table is the map. "≤k" is every order that departs from the first option at most k times. "ended" is the walk of a request ended at every round.

| Family (file under `families`, or `families.rs`) | There to reach | Gate walks |
|---|---|---|
| `a_diamond` (`families.rs`) | a body's read, a lookup's read, a lookup that follows or joins a run alike | two paths, every order; all, ≤4; ended, ≤2 |
| `a_diamond_at_two_priorities` | a ready node moved to another rank | every order; two paths with every entry offered, every order |
| `cells_alike_until_one_reads_the_other` | a joined lookup that must have let go when the run comes to wait on it | every order |
| `a_pair_over_a_member_not_declared` | a read of several nodes, one answered as soon as it is asked for | every order |
| `a_call_and_its_child` | a path waiting on its parent; a declarer waiting on its child; a declarer dropped as it declares | every order; ended, ≤2 |
| `a_call_that_calls_itself` | children declared without end, stopped by the depth setting | every order |
| `a_ring_of_two_and_its_reader` (`rings.rs`) | a ring of two bodies, and a reader it blocks | every order; ended, ≤1 |
| `a_ring_of_three` | a ring found while a member is still a lookup | every order |
| `cells_that_wait_on_themselves` | a ring of one; a ring of a body and a path below it | every order; ended, ≤1 |
| `a_ring_through_a_guard` | a ring through a path that waits on its parent | every order; ended, every order |
| `a_ring_that_reads_another` | two rings at one rest, one reading the other; readers on neither | three paths, every order; two paths, every order |
| `a_child_whose_declarer_ends_on_a_ring` | a child that answers as declared whether asked before its declarer or after | every order |
| `a_reader_that_goes_on_past_a_ring_to_join_another`, `…_to_join_one_of_two` | fault 1 | ignored for #13233 |
| `sections_on_two_resources` (`sections.rs`) | sections of two resources delivered in either order | two paths, every order; all, ≤2; ended, ≤1 |
| `sections_beside_a_ring` | a ring that stands while a section is held | ≤2 |
| `alike_over_a_held_section` | a lookup joined to a run whose section is held; a run dropped while joined | every order; ended, ≤1 |
| `a_call_whose_child_runs_a_section`, `a_call_whose_child_reads_a_section` | a call dropped while its child's work is in flight, and run again | every order; ended, ≤1 |
| `a_section_that_panics` | a failure outside the inputs: its readers pending, the rest answered | two paths, every order; all, ≤2 |
| `alike_until_one_fails_outside` | a joined lookup that must have let go when the run fails outside the inputs | every order |
| `a_solve_and_its_readers` (`solves.rs`) | a body reading through a view; one view closed as the next opens | two paths, every order; all, ≤4; ended, ≤1 |
| `a_solve_its_constraint_reads` | the opener's own path under its view: a ring | two paths, every order |
| `an_inner_solve_beside_an_outer_one` | a node under a view answering as its path does in the snapshot | ≤3; ended, ≤1 |
| `a_solve_whose_trials_read_one_alike` | a ring made by a join, which is no cycle | ≤4; ended, ≤1 |
| `a_reader_of_a_solve_that_joins_a_ring` | fault 1, with ordinary kinds | ignored for #13233 |
| `a_stored_solve` (`stored.rs`) | a lookup checking a stored solve's record in a view | every order |
| `a_ring_of_lookups` | a ring whose members are all lookups when first found | every order |
| `a_mutual_reference_that_is_no_ring` | lookups waiting on one another in a chain, which miss and run | every order |
| `a_checked_solve_beside_a_ring_in_its_check` | two rings at one rest, one through a lookup that checks a stored solve and one of a body in the view it checks in, which closes as the lookup is made to miss (fault 2) | every order |
| `a_reader_of_a_cell_that_changes` (`edited.rs`) | an inherited entry re-checked, for the walk or for a reader | every order; ended, ≤1 |
| `a_reader_the_edit_leaves_alone` | a walk that ends with nothing to check, and paths that wait on its end | every order; ended, ≤1 |
| `a_change_that_stops_below_a_reader` | a walk that stops where an answer is as it was | every order |
| `an_inherited_path_beside_a_held_section` | an inherited path demanded while the walk waits on a section | ≤3; ended, ≤1 |
| `a_costly_node_under_a_reader_that_stays`, `…_that_leaves` | an entry whose section waits for a demanded path, which comes, or comes only when asked | every order, and ≤2; ended, ≤1 |
| `a_ring_only_the_walk_reaches` | a ring no demanded path waits on: it waits whole, and the walk goes on | every order |
| `a_ring_the_edit_makes` | a ring of kept cells whose lookups start again one by one under a walk | every order; ended, ≤1 |
| `a_kept_solve` | a view-opener re-checked on what its views read | ≤2; ended, ≤1 |
| `a_kept_call_and_its_child` | a kept call re-checked, declaring its child again; with a request ended, also one that has left the index as it does so, for a demanded reader that waits on it (fault 3) | every order; ended, every order |
| `a_call_let_go_while_it_is_checked` | a kept call whose one reader leaves it while its re-check waits on a section, so that it has left the index as it declares its child again and no demanded path waits on it (fault 3) | ≤2 |

Three tests beside the walks read a counter to show that a design does what its family is for (`gate_walk.rs::counted`): a stored solve's body is not run again; two nodes alike over a held section start two sections, not three; a costly node waits for its kept reader to come for it.

## Coverage record

The covered files, each one's blob id and what of it the check describes are in `coverage.toml` beside this file, the one home of that list. `tests/infra/test_skill_coverage_records.sh`, a merge-gate member, fails while any listed file's `git hash-object` differs from its recorded blob, naming the file and how to read its change. The last re-confirmation is the last commit that changed the record, `git log -1 --format='%h %ad %s' --date=short -- .claude/skills/eval-core-eventually-answered/coverage.toml`, whose message carries the evidence; that commit is the sync commit `/maintain-formal-verification-skill` asks for.

### Re-confirming the record

Follow the eight steps of "RE-CONFIRMING A RECORD" in the docstring of `tests/infra/test_skill_coverage_records.py`, the one home of what every skill's re-confirmation shares, what a reviewer asks for and what the gate does not do among it. This skill's own parts of those steps:

- **Step 3, the check.** Run the command under "Run it" and see every walk pass with each count it must reach above zero; a walk fails itself on a zero count. The tests ignored for a fix task are not part of a pass: see "What the check found on main".
- **Step 4, the reading.** A test-bed entry (`toy.rs`, `ticking.rs`, `every_order.rs`) is re-confirmed the same way as a source entry, by reading what changed in what the check reads of it: a toy kind that reads otherwise changes what a family's design is.
- **Step 5, the variants.** Re-apply each changed rule's rows from "Shown to fail". The rows live as one patch with a runner (`/home/leo/.claude/spawn-briefs/reify-formal-verification/t4-eventually-answered/scratch-breaks/`), which builds every break once and switches each on by an environment variable; "Shown to fail" says which it does not hold as the code now stands. For a new rule, "When a change is intended" asks for a family, and a row.
- **Step 8, the evidence.** The check's `test result` line and the per-walk lines of the families that reach the changed code.
- **The cost the gate leaves to the task.** A rebuild and about 125 CPU-seconds of check.

## Shown to fail

Each row is a scratch change to the crate's source, applied on 2026-12-30 to the tree of the commit "test(eval-core): the wider walks of the liveness check, for the offline deep-test lane", in one scratch build that holds every break behind the environment variable `T4_BREAK`. The gate filter was run once under each and once under none (the control passed as the clean tree does), and the patch was dropped. The patch, its runner and a README naming each break are kept outside the repository, in `/home/leo/.claude/spawn-briefs/reify-formal-verification/t4-eventually-answered/scratch-breaks/`. Of 49 breaks, `r1` and `r2` below among them, 36 are caught and 13 are not; none hung a gate test. "Tests" is how many gate tests failed; those ignored for a fault were not run, and the breaks were not run against the wider walks. `p/c` is a call's child. Two of the caught, `m9` and `m11`, fail no test in the core's own order: only the walk of other orders finds them.

#13236 changed `break_rings` later that day and turned on the walk of a stored solve checked beside a ring. On its fix, the commit "fix(eval-core): what a ring's nodes answer is worked out before any lookup is made to miss", `f1`, `m4`, `m10` and `a1` were applied again and `r1` was added, in one scratch build, and dropped; the counts in those rows are from that run, and the other rows were measured with that walk still ignored. The patch predates the fix. Its two hunks in the later part of `break_rings` no longer apply, the one that holds `m4` and the one that holds `m10` and `a1`: re-derive those three by hand from their rows, `a1` now in `cycle_answers`. `git apply --reject` applies the rest. The patch does not hold `r1`.

#13239 changed `Executor::redeclare` on 2026-12-31 and turned on two walks of a kept call. On its fix, the commit "fix(eval-core): a re-check declares its child again from the entry it holds", `f15` was applied again and `r2` was added, in one scratch build, and dropped; the counts in those two rows are from that run, and the other rows were measured with the two walks still ignored. The patch does not hold `r2`.

| `T4_BREAK` | The broken variant | Tests | Caught by, and one message |
|---|---|---|---|
| `f1` | `Executor::break_rings` does not see a ring's lookups as lookups | 2 | two solves alike, both walks: `R/u1 is told Failed(BlockedBy …), where the design gives Int(1)` |
| `f2` | `Executor::defer` ignores an answer already there | 4 | the inner solve and the two solves alike, both walks of each: `at rest with no ring of waits left, live requests still want […]` |
| `f3` | `finish::released` does not tell a deferring node of the answer | 4 | the same four: the same panic |
| `f4` | `Executor::take_up_declared` leaves a declared child waiting on its parent | 9 | every walk of a call and its child, the kept call among them: `R/p/c is told Failed(Cycle), where the design gives Int(6)` |
| `f5` | `Executor::release_joined` does not queue a released lookup | 34 | most families: `at rest with no ring of waits left, live requests still want […]` |
| `f6` | `resolve::declared_below` forgets a declared child once its parent is answered | 1 | a child whose declarer ends on a ring: `R/p/c is told Failed(Cycle), where the design gives Failed(BlockedBy …)` |
| `f7` | `ReadyQueue::place` loses an entry moved to another rank | 2 | both walks of the diamond at two priorities: `live requests still want […]` |
| `f9` | `InProgress::ended` leaves an ended run standing at its key | 11 | the ended walks: `live requests still want […]`, for a path asked again after a time budget of 7 ticks |
| `f10` | `Executor::turn` counts one running section as none | 20 | every family with sections: `live requests still want […]` |
| `f11` | `cycle::Walk::place` takes a node that waits on itself for no ring | 4 | the self-waiting cells and the ring that reads another, both walks of each: `live requests still want […]` |
| `f12` | `Executor::ring_search_roots` does not search from the walk's entry | 2 | both walks of the ring only the walk reaches: `live requests still want […]` |
| `f13` | `Executor::pull_unconfirmed` sets a deferred entry aside for a demanded reader too | 1 | by a counter only, `gate_edited::a_costly_node_waits_for_its_kept_reader_to_come_for_it`: no answer differs, only when the work is done |
| `f14` | `Executor::end_outside` does not fail the readers of a failed node | 2 | both walks of the section that panics: `live requests still want […]` |
| `f15` | `Executor::redeclare` does not file a child declared again | 3 | the kept call and its child, both walks, and the call let go of while it is checked: `the run is not at rest after 10000 rounds`. Outside the gate filter, the direct test in `inherited_children.rs` never ends under it: the turn goes round for ever, and no schedule stops it |
| `f16` | `Confirming::walk_on` says a waiting walk moved | 10 | the costly-node, inherited-path and ring families after an edit: `the run is not at rest after 10000 rounds` |
| `f17` | `Executor::walk_on_snapshot` says a paused walk moved | 7 | the seven ended walks after an edit: `the run is not at rest after 560 rounds` |
| `m1` | `Executor::release_joined` leaves a released lookup's wait on the run | 3 | alike until one fails outside: `R/c is told Pending(SectionPanicked …), where the design gives Int(1)`; and both walks of the solve its constraint reads |
| `m2` | `Executor::hand_over` gives a section's product to whatever body runs at the node | 1 | by a count only: three orders of the node joined to a run deliver a section out of turn where the family can have none. The answers are right, since either run's section gives the same value; `eval-core-released-once` owns the fault itself |
| `m3` | `Executor::await_nodes` awaits and works out its nodes in one loop | 5 | a pair over a member not declared, and four call walks: the core's own `a reading is answered once every node it awaits is` |
| `m4` | `Executor::break_rings` does not mark the lookups it starts again | 4 | both walks of both ring families after an edit, by a debug assertion of the core: `a body starts with no demanded path waiting on it only for the entry a walk … works on` |
| `a1` | `Executor::cycle_answers` (at the first sweep `break_rings`) does not hold a ring's answer to its node's level: `reached` in place of `reached.min(level)` | 1 | the stored solve checked beside a ring, in the core's own order, by a check of the core: `an answer in StateId … depends on no substitution deeper than its own level Dependence(0), but the one at PathId(1) depended at Dependence(1)` |
| `r1` | `Executor::break_rings` works out what a ring's nodes answer after the restarts: the match on the broken rings keeps the nodes of each `Ring::Answered`, and `cycle_answers` is called on them after the loop that makes the lookups miss, in place of in the match | 1 | the stored solve checked beside a ring, in the core's own order: the core's own `work on a state keeps its index` |
| `r2` | `Confirming::inherited` reads the index alone, not the entry a re-check holds | 2 | the kept call and its child with a request ended, and the call let go of while it is checked, both in the core's own order: the core's own `a child is declared again from its declarer's inherited entry` |
| `m5` | `Executor::withdraw` leaves a withdrawn path among those waiting on a parent | 23 | the ring through a guard, the self-waiting cells and every ended walk: `live requests still want […]` |
| `m7` | `Executor::take_up_declared` takes up again a child whose body runs | 2 | both walks of the call whose child reads a section: `a reading is answered once every node it awaits is` |
| `m9` | `InProgress::left` leaves a lookup that left a run among its joiners | 1 | the two solves alike with a request ended, one departure: `R/u2 is told Pending(WaitedOutsideCore), where the design gives Int(1)`. No test fails under it in the core's own order |
| `m11` | `cycle::Walk::visit` lowers to a node already placed | 1 | the ring that reads another, asked for w and c: `R/c is told Failed(Cycle), where the design gives Failed(BlockedBy …)`. No test fails under it in the core's own order |
| `forgets` | `Executor::turn` forgets a section whose body was dropped | 7 | the ended walks over sections: `the sections in flight and the sections started, as the bodies noted them and as the core counts them` |
| `never-stops` | a request's stopwatch never stops (`Allowance::stop`, `Requests::note_wanted`) | 19 | every ended walk: `the core ended a request with TimeBudgetExhausted … that had been told at every path it demands` |
| `inherits-nothing` | `Executor::inheriting` lets an edited snapshot inherit nothing | 18 | every test of `gate_edited`, by counts only: no request waits for a confirmation. No answer differs, since nothing inherited is as right as afresh |
| `walk-end-tells-nobody` | `Executor::walk_ended` tells no request | 6 | the kept readers, the inherited path and the kept call: `live requests still want […]` |
| `w1` | `Waits::release` gives back one waiter too few where several are freed | 64 | nearly every walk: `at rest with no ring of waits left, live requests still want […]` |
| `w2` | `Waits::forget_all` leaves a dropped node's own waits in place | 20 | the calls and the ended walks: `R/p/c is told Failed(Cycle), where the design gives Int(7)` |
| `w3` | `Waits::forget_all` ends the wait for the dropped node but not for the node it awaited | 4 | the ended walks of the solves, the kept solve among them: the core's own `work on a state keeps its index` |
| `w4` | `Demanded::unmark` (`waits/demanded.rs`) leaves a node demanded after the last request that wanted it has ended | 7 | ended walks, those of the ring of two and of the diamond among them: `live requests still want […]` |
| `s2` | `InFlight::deliver` does not mark dead a resource whose section panicked | 3 | both walks of the section that panics, and alike until one fails outside, by the ledger: `the sections in flight and the sections started …`. No answer differs |

**Not caught.** Each of these passes the whole gate. "Reached" was measured by a second scratch build that counts how often the gate comes to the point where the break would act (`reach.patch` beside the breaks).

- **`f8`, `Executor::drop_unawaited_bodies` drops a body a demanded path came for meanwhile.** Never reached, of 8192 listed bodies: it needs a request that comes for a body between its listing and the next step, and no family asks then. The test `cheap_look::facing_the_core::a_body_a_request_comes_for_after_it_was_listed_to_be_dropped_runs_on` holds it: it fails under the break, a body's work run twice.
- **`m6`, `Executor::take_up_declared` does not drop a declarer nobody wants any more; `m8`, `Executor::await_nodes` goes on after its reader was dropped.** Each reached 4096 times: work goes on for nobody, ends, and nobody is told. `eval-core-no-extra-work` owns them.
- **`m10`, `Executor::break_rings` withdraws and answers each node of a ring in one loop; `a2`, `Executor::charge_resolution` charges only the requests that want the path itself.** Only what a paths budget is charged changes, and the ended walk lets a budget end its request at any point before the last answer. Rule P4 of `eval-core-snapshot-function` is the nearest check.
- **`m12`, `Executor::demand` goes on for a request that has ended.** Reached 512 times, by a paths budget that ran out as its request opened: `Requests::want` ignores an ended request, so only work for nobody starts. The harm needs a path already answered as the request opens, which no budgeted request here has. No skill owns it; `tests/eval_core/store_budget.rs` is the nearest.
- **`a3`, `Executor::prune` prunes a snapshot whose work another still waits on.** Never reached: it needs a lookup on one snapshot joined to a run on another that the host has let go.
- **`a4`, `Executor::turn` takes in no report of a resource thread.** `Core::wait`, which the harness always calls next, takes it in.
- **`a5`, `Executor::ensure` does not hand in what a new wait loosened.** Never reached with a node that loses its last demanded waiter there.
- **`a6`, `InProgress::ended` leaves the requests an ended run made to be followed.** Reached 131072 times: a toy body repeats itself, so an ended run's request is the one the new run would make. It needs a body that reads something else the second time.
- **`w5`, `Demanded::repair` lets a ring of waits keep itself demanded.** Reached at least 512 times: the ring is worked on for nobody, and a later request finds it and is rightly told "cycle". The crate's unit test `waits::tests::the_kept_answers_follow_from_the_roots_whatever_rings_the_waits_hold` holds it.
- **`w6`, `Waits::add` does not give the awaited node a higher waiter's rank.** Reached at least 8192 times: rank decides only what is taken first. The same unit test and `scheduling::a_low_priority_body_that_high_priority_work_waits_on_runs_before_other_low_priority_bodies` hold it.
- **`s1`, `InFlight::deliver` takes the latest finished section in place of the earliest.** Never reached: the walk lets one held section finish at a time, so two are never finished at once. The tests of `sections` and `released_once` pass under it too, and nothing was found that holds it. Which of two finished sections is delivered first when nothing holds them back is the timing of threads (gate #13226).
A break that passes here because no answer differs and rest is reached is outside the property, not a gap in the check. A break that is never reached (`f8`, `a3`, `a5`, `s1`) is a gap: a family that reaches it is what "When a change is intended" asks of a change to that code.

## Reading a failure

A failed walk prints, in the code's words: the family; how its paths were asked; the choices of the failing run, each as "ready 1 of 3" or "section 0 of 2" (the option taken, counted from 0, of how many), up to the last choice that took another option than the first; and what broke. The walk looks again for a failing order with fewer departures from the first option before it reports, so the choices printed are few.

To replay it by hand, write a `Schedule` that takes the printed options in order and then 0 (`choices.rs`, `Plan::Following`, is that schedule), build the family's core with it, and make the same requests; `tests/eval_core/scheduling.rs` ends with a small test that builds a core with a schedule.

What broke is one of:

- **"the run stopped: …"**: a panic. Either the core's own (`at rest with no ring of waits left, live requests still want […]` is `Executor::refuse_stuck`: a node was left waiting on nothing that will ever answer), or the walk's bound: `the run is not at rest after N rounds, the most it may take: …`, which says how the bound was made (ten times what the core's own order took for the same requests, and ten more; 10000 for that first run in the core's own order). A run past its bound is an endless loop unless the change under test made some order legitimately far longer than the core's own: read the last choices, and count what a round did, before deciding.
- **"… is told X, where the design gives Y"**: an answer differs from what the family states for that path. If the same path asked ALONE on a fresh core gives Y (the walk checks that first, and fails there if not), the answer depends on the entry or on the order: that is the fault this check exists for.
- **"at rest, a live request has been told nothing at …"**, **"a request is told … at …, after …"**, **"a request already ended is told …"**, **"the core ended a request with … that had been told at every path it demands"**, **"the core ended a request with …, not by its budget"**, **"no request of the run is one of …"**, **"the core told …"** (an intermediate answer or a note of progress): what a request is told, or its order, is broken (`transcript.rs` has the rules, from contract 9 and `Event`'s doc).
- **"some order still ends the request at a budget of N, the most rounds a run may take"**: the ended walk raised a budget to its cap and a request was still ended by it. A budget that large outlasts any run, so the core ended a request it should not have.
- **"the sections in flight and the sections started, as the bodies noted them and as the core counts them"**: the core and the test's ledger of held sections disagree: a section the core started and forgot, or one it counts and never ran.
- **"choice N is among other options than in the run this one follows"**: two runs given the same choices did not behave alike. Something other than the schedule decided the run, most likely a thread's timing. That is a fault of the check or of the core's determinism, and is never to be retried away.
- **"the counts the walk left at zero"**: no answer is wrong; a family no longer reaches what it is there for (the core takes another route, or a toy kind changed). Find out which before touching `gate_walk.rs`.

Real fault or fault in the check:

- **Suspect the core** when the path asked alone gives what the design says and some order or entry gives another answer, or no answer; and when a run does not come to rest.
- **Suspect the check** when the family's stated answer is itself what looks wrong, when a toy kind in `tests/eval_core/toy.rs` changed, or when the failure is a zero count.
- **A starved order.** If the failing choices keep taking the same position while another entry stays ready through all of them, the run breaks the stronger statement the walk holds, not the property. No run on today's core does. Bring such a failure to Leo with the choices, and do not narrow the walk to fair orders to make it pass.
- The oracle is the same crate: a fresh core without a schedule asked for one path alone, held to the answer the family states. A fault that makes every order and every entry answer alike and wrongly, at a path whose stated answer was copied from the core, passes here; `sequences/` (the random-sequence test against a reference interpreter) is the check for those.

**A finding stays a finding.** If the code on main breaks the property, do not weaken a family, an extent or a rule of the transcript, and do not fix the core in the same breath. Report the printed counterexample, search the task store for it (`search_tasks`, and `get_task` on ids you were given), and bring it to Leo. A family that holds an open fault keeps its test, `#[ignore]`d citing the fix task. Only Leo changes `docs/evaluation-core-contract.md`.

## When a change is intended

- **A new sort of wait** (a node waits on something it did not before): add a small family whose design reaches it, asked in every way, and show that a scratch break of the code that releases the wait makes the family fail. Add the row to "Shown to fail" and to the patch.
- **A new way a ring is found or answered**: a family with that ring beside another piece of unfinished work, since the faults this check found all lie where two things come to rest together.
- **A new way a request ends, or a new budget**: let the ended walk (`ended.rs`, `allowance.rs`) end a request that way at every round, alone and beside another.
- **A new host call that can come between turns**: a way of asking (`family.rs`, `Entry`), walked by every family it applies to.
- **A change to what the schedule is offered or told** (`src/schedule.rs`, `ReadyQueue::pop`): `choices.rs` is the one place that reads it; its unit tests and `scheduling.rs`'s test of the hook change with it. A change that lets a host act between two steps of a turn makes every walk here too narrow: say so to Leo before building on it.
- **Cost**: a third asked path multiplied a family's tree by 30 to 45. Measure a family's tree before fixing its extent, prefer a design of two asked paths walked in every order to a larger one cut short, and keep the gate near its present time. A family with sections costs wall time, since each order waits on threads.
- **A new family** gets a function under `families/`, a test in `gate.rs` and, where its gate extent is cut short, one in `eventually_answered_wider.rs`.

## Not covered

- **The timing of the core's threads.** Every run here is played on one thread, and the sections of the check's two resources are held and let through one at a time. Which of two reports reaches the core first when nothing holds them, a release racing a wait, a cancel racing a finish: not walked. Leo ruled on 2026-12-30 (esc-10948-1) that Loom walks them once #12293 has moved the resource threads: gate #13226 for this statement, and gate #12252 for the statement of releases.
- **A loop inside one step.** A round is counted each time a turn comes for ready work. A loop that never does (in the work queue of one answer, a lookup following the store, a drop, the search for rings) is not bounded by the check and shows only as the test runner's time limit.
- **A host acting between two steps of a turn.** The interface gives it no way to, and the hook adds none.
- **A demand replaced, and a request ended by the host on a snapshot that is not edited.** The statement holds the demand stable. The one host end walked is that of the older snapshot's request after an edit. `eval-core-snapshot-function` walks both, and `tests/eval_core/demand_changes.rs` and `ending.rs` test them.
- **What a budget charges, store budgets and trimming.** The ended walk holds what a request ended by a time or a paths budget may be told, and that its end strands nothing; it holds nothing of which budget ends a request, which may depend on the order (contract 7.6). No request here has a store budget and no run trims. A paths budget charged one path too many (`break_rings` answering before it withdraws) and an answer told after a store budget ended its request are not caught here: rule P4 of `eval-core-snapshot-function` and `tests/eval_core/store_budget.rs` are the nearest checks.
- **Which bodies run, run twice or run for nobody**, and what is released: `eval-core-no-extra-work` and `eval-core-released-once`. A call that goes on after declaring the child its last waiter waited through, work started for a reader already dropped, and a section's product handed to a run that did not start it each pass here, since no answer differs and rest is reached.
- **Which answer is right.** Each family states its answers, and the oracle is the same crate asked another way. That a larger design's answers are right is statement T1's, held against the reference interpreter by `tests/eval_core/sequences/`.
- **Results that are not deterministic, what was there last time, partial results and notes of progress.** Every kind of the walks claims determinism, ignores `previous` and publishes nothing. A path told pending and then final is held only by the transcript's own unit tests: no family has a failure outside the inputs that goes away.
- **A failure outside the inputs together with a request ended.** The section that panics is not walked with a request ended.
- **More of an edited snapshot.** An edit made while the snapshot before is unfinished, and an edit of an edit, which inherit an unfinished confirmation; a demand replaced, two priorities, an input added or removed, a limit setting changed, or a failure outside the inputs across an edit; a budget ending a request while the older snapshot is also let go. Tasks #12118, #11995 and #10601 change this ground: the families assert answers and rest only, through the public interface, so that they should survive them.
- **Combinations no family makes.** Two priorities with sections; an earlier core's store with a request ended; more than two resources; a view inside a view beyond the inner solve; a guard or a collection under a trial.
- **Orders beyond a walk's extent.** Where a gate test says "in orders near the core's own", only the orders that depart from the first option a few times are walked, and the wider walk goes further without reaching every order of the largest families (the diamond asked for three paths has about 200,000 orders; sections beside a ring, about 2.3 million).
- **The debug mode.** No core of the walks is built in it, so nothing here re-derives an answer or re-runs a claim.
- **The solver's entries of statement T4** (catalogue S15 and S18: a solver library that calls back on a thread of its own; a pool of one). Nothing of them is in the core.
- **The instance layer** (`crates/reify-eval-instances`), and with it catalogue entry I25, that the expression evaluator's rounds end. The adapter is given each batch of answers whole, so the order ready work is taken in reaches it only between the executor's steps, which the families here walk with toy kinds. What bounds the number of rounds is argued from `adapter/rounds.rs` and tested on hand-written units there (`rounds/tests.rs`, `round_reads.rs`); no walk runs a `.ri` design under a schedule. A host of instance kinds can be given one from a test inside that crate (`host::core_calls`), not through its public interface.
- **Real kernels, the old engine (`crates/reify-eval`), and everything above the core.**
