# Evaluation core: a costly step waits for a demanded path ("one cheap look")

**Status:** Approved by Leo on 2026-12-15 ("Approved", to the contract wording and to the plan as a whole; section 7.4), and decomposed the same day into the tasks of section 1. The eight questions he ruled earlier that day are in section 7.3. No contract text has changed yet: each entry of the amendments file lands with the task that carries it. His rulings are stamped on task #11515.

**Parts.** This file is the plan. `…one-cheap-look.contract-amendments.md` holds the contract text proposed, entry by entry ("A9", "R12" below are an entry and a sentence of it). `…one-cheap-look.designs.md` describes every test design named below.

**Contract:** `docs/evaluation-core-contract.md`. "Contract 4.4" means section 4.4 of it.

**Parent plan:** `docs/prds/evaluation-core.md`, the build plan of the crate `crates/reify-eval-core`. This PRD settles its section 13.1, points 1 and 2 (the order in which kept nodes are re-checked, and whether the three demands of contract 4.4 can be met together).

**Code anchors:** by symbol or file, read at main `88dbfa2baf` (2026-12-15). Main moves fast; re-locate at implementation time.

## 1. Goal

After an edit, the new evaluation core confirms what the new snapshot inherited. Three things are asked of that work: right answers; work that follows the change (the growth invariant G1 of contract section 11); and that nothing costly is computed for a branch its reader is about to leave (the reader-first bullet of contract 4.4). The core on main keeps the third one read deep and breaks the second on some designs. This PRD lands the rule Leo chose on 2026-12-15, which keeps all three for costly work at every depth, and says exactly what it gives up.

**The leaves at a glance.** Section 11 gives each in full.

| Leaf | What it lands | Task |
|---|---|---|
| α | The bench: every adverse design in the merge gate, before any rule changes | #12117 |
| β | "Which work in progress is still awaited" kept up to date; main's whole passes over demanded work removed | #11524, rewritten |
| γ | The rule, in its first version | #11515, rewritten |
| δ | A reader of a waiting node is not touched until a demanded path comes for it | #12118 |
| ε | An untouched entry below everything unresolved is taken as it was | #10926, rewritten |
| ζ | Decision gate for Leo: keep a body where it stood? | #12119 |
| η | Close of this PRD | #12120 |

## 2. Background

**The finding.** On 2026-12-08 the snapshot-function check (one of the crate's four standing checks) found that `confirm.rs::Walk::decide` asks only an entry's direct readers. A costly node two reads below a reader that leaves its branch (the mesh under an FEA behind an `if`) is rebuilt for the branch just left. No answer is wrong. Leo ruled the same day, on decision gate task #11499, that reader-first reaches every depth: "This should apply."

**The first attempt.** Task #11515 built a search upward from each changed node. It kept the rule at every depth and broke G1: its cost depended on the order in which paths were first seen, and grew with the square of a branch's depth. Its branch `task/11515` is unmerged and does not land. Its escalation esc-11515-4 is open.

**What was measured, with Leo, from 2026-12-13 to 2026-12-15.** Three scratch builds, never merged, each with its report under `/home/leo/.claude/spawn-briefs/sitting-2026-12-13/`:

| Report | Short name | What it measured |
|---|---|---|
| `readerfirst-11515-ordering-scratch-report.md` | | Leo's own ordering, "act only on a node that is certain". Right answers and no costly run for a branch just left; its index entries touched grew, where a walk that never waits does not grow, on 12 of 37 designs |
| `readerfirst-11515-cheap-look-report.md` | CL | The rule of this PRD, in two versions |
| `readerfirst-11515-passes-report.md` | PS | The removal of two costs of that build which no counter saw |

The design document Leo ruled from is `readerfirst-11515-design.md` in the same folder.

**What Leo ruled.** All quoted; none is re-asked.

- 2026-12-15, the rule: "One cheap look". Measure it before landing: "yes". Main's own growth beyond G1: "Yes, it's a defect." A cheap part run for a node no request waits on counts against no request's budget and has a counter of its own: "Agreed."
- 2026-12-15, landing: a PRD, "Subject to the resolution of my request above, yes". "Implement Drop first, with a milestone to decide whether to upgrade it to Keep." Tests and standing checks count costly steps, not body starts: "yes". The counter he means: "cheap parts run that nobody came for".
- 2026-12-15, his request, of a whole pass over demanded work at every wait and a scan of waiting entries at every decision: "these sounds like undesirable scaling to me and should be removed. establish, as soon as reasonably possible, whether they can be removed. if they can't be removed then that should come back to me for more design work at whatever point that becomes clear (PRD, Architect, etc)." Both were removed, built and measured (PS). Nothing was found that cannot be removed.

## 3. Scope

**In scope.** The rule in its first version ("Drop"); the property it needs, kept up to date; the removal of main's whole passes over demanded work; the counters; the tests and standing checks; the contract text; the repair of task #10926 as its own piece; the decision gate for the second version ("Keep").

**Out of scope, each with its owner.**

- The second version itself (a body that stops at a costly step is kept where it stood). Decided at the gate of leaf ζ.
- Narrowed demand (one counted index entry per reader let go when a demand shrinks across an edit): task #12070, filed on Leo's ruling of 2026-12-15, independent of the walk.
- The paths-budget charge that walks every waiter of a path (`Executor::charge_resolution`, quadratic on a chain by its own comment): task #10695. It asks which requests reach a node, a set per node, not the one bit this PRD keeps.
- The search for rings of waits at each rest (`cycle::broken`), which walks everything live requests wait on. It is on main today, runs per rest and not per wait or per decision, and is not removed here. Leaf β makes its steps visible to a counter.
- Three other scans the passes job found and did not measure, none of them made at a wait or at a decision: the filter over entries being worked on at each turn of each walk (`Executor::walk_on_snapshot`), the copy of a walk's changed set when a newer walk takes over, and the reach from a run to a lookup at each join (`InProgress::joinable`). Leaf β's counter makes them visible; no leaf removes them.
- Partitioning `executor.rs` (2,145 lines on main): task #12101.
- The time budget, priorities and the rank of confirmation work: task #10575.

## 4. Who consumes this

The parent plan passes the PRD skill's consumer gate on a stated basis: the crate has no product consumer yet, so a leaf's signal is a named test that runs in the merge gate, or a number read from the counters. Leo granted that for the parent plan ("Agreed. You're allowed an exception to that rule on this occasion."). This PRD is a part of the same crate's build and takes the same basis; Leo confirmed that it extends (Q8, section 7.3).

| Mechanism | Contract | Consumer in this PRD | Later consumer |
|---|---|---|---|
| "Which work in progress is still awaited", kept up to date | 4.1 (A6) | The executor's own withdrawals (leaf β); the rule's test at a costly step (leaf γ) | The same, for every kind |
| A costly step withheld from a node no demanded path waits on | 4.4 (A9) | The sectioned toy costly kinds and the growth tests of leaf α | The geometry and compute kinds (milestone #10611, migration step 5): a mesh, a shape or an FEA under a reader that leaves is not rebuilt |
| The counters | 2.4 (A2, A3) | The growth tests; the standing checks; the gate of leaf ζ | The session layer's measurements; the Keep decision on real kinds |

## 5. The rule

### 5.1 In words

The contract text is in the amendments file, entries A6 and A9. In short:

1. After an edit, while a live request is on the snapshot, the core takes the kept nodes that read something changed one at a time, lowest first: each after everything its inherited answer read. This is the order main's walk already uses.
2. The node whose turn it is is re-checked. Where something it read differs it is answered again: from the store where a result is there, otherwise by starting its own body.
3. A **costly step** is the start of a section given to `cx.exclusive`, or the start of another node's body to answer a read or a child declaration. It is taken for the node whose section or body it is. A node's **cheap part** is what its work does before it needs a costly step that may not be taken.
4. A demanded path **waits on** a node when a live request is waiting for the node's answer, or a node that a demanded path waits on is waiting for it. Only waits that work in progress is making now count; a read recorded in the old snapshot does not.
5. A node that no demanded path waits on does only its cheap part. Where it needs a costly step that may not be taken, its work is dropped and it waits. A kept node that reads it cannot be confirmed either, and waits in turn.
6. When a node on a demanded path reads a waiting node, the waiting node is worked out from the start, costly steps included.
7. A waiting node that nobody came for is removed from the index.

"Drop", the version built first, is items 5 and 6 as written: the work is dropped and done again from the start. "Keep" would hold the body where it stood.

### 5.2 What it promises

- **Answers** as a fresh evaluation gives. Measured: no answer differed on 168 design lines or in the 29 tests written for the rule (PS 5.7), or anywhere the crate's suite compares answers (CL 1).
- **No costly step for a branch just left, at every depth.** Measured: no section, no body of another node, no trial of a solve and no element of a collection started for a node no demanded path waited on, on every design and session that tests it (CL 1).
- **The cost of main's walk, run without waiting, wherever nothing costly waits.** Measured: with the repair of leaf ε off, exactly the plain walk's index entries touched on every design with no costly node that waits (CL 3.4). One reservation: in the scratch a child a running body declared was decided by the first attempt's search, which does not land. Whether the promise holds for designs with declared children under the form that lands is not measured (decision D4).

### 5.3 What it gives up, as measured

All figures are index entries touched for the edited snapshot, toy kinds, from CL 3 and 4. "Plain" is main's walk with its decision replaced by "always re-check": it never waits, and it runs the costly body for a branch just left. The designs are in the designs file, groups B and C.

| Where | Plain | The rule, first version | Why |
|---|---|---|---|
| Nothing costly waits | the same | the same | The rule only acts at a costly step |
| N nodes read one costly value whose answer comes out the same; one demanded total | 3 | 2N + 5 | The value waits, so the walk cannot know it is unchanged. Each reader is touched once as it waits and once when the total comes for it |
| The same, the answer changes | 2N + 5 | 3N + 6 | Each reader is touched once more, to be made to wait |
| K such values, each under a chain of depth d | 2K + 1 | K(2d + 3) + 2 | The same, per chain cell |
| A branch of depth d is left | 2d + 7, and the costly body runs | 2d + 7, and nothing costly runs | Each node of the branch waits, then leaves the index |

Four more costs, each stated in the contract text:

- **A cheap part can run for a node that turns out unwanted.** It is the rule's one exception to "nothing is evaluated that is not demanded". Where the body takes no costly step it runs to its end and its result is stored.
- **A cheap part's reads are not bounded.** One cheap part reads whatever its body reads before its first costly step, answered from the index or the store. A body that reads N stored nodes makes about 2N store lookups for nobody.
- **A costly node that is wanted runs its cheap part twice** under the first version, and its path is resolved twice. After an edit this is the usual case for a costly node that is not itself demanded: its turn comes before its reader's. The second version removes it. The counter "cheap parts run twice" measures it.
- **A kind that computes in its own body, not in a section, is not protected.** Its heavy work is part of its cheap part.

Leaf δ aims to bring the second and third rows of the table down to N + c and to the plain figure. That is argued and not built.

### 5.4 What keeping the property costs

"A demanded path waits on this node" is reachability from a root in the wait relation; the roots are what live requests want. It is the property Jane Street's Incremental calls *necessary* and keeps by counting parents. Counting errs where waits form a ring, so the scratch keeps, for each such node, the one thing it hangs from, and re-hangs only what is below a cut. That is exact with rings present (PS 2 and 3; a unit test against the reach over random changes, with rings).

- Where nothing waits it costs two steps for each path a request demands (PS 5.3). Main does nothing there today.
- One event costs the part hanging below what was cut. Ramalingam and Reps (1996) prove that on a graph with rings no method that works from the change can promise a cost in proportion to the nodes whose answer changes (PS 3). So the design rule is to cut together what ends together: a request's roots, a failure's waiters, a run's joined lookups, a closed view's nodes.
- Measured, on the scratch of the rule: on the two designs built to show the old costs, the whole-pass counter went from 10,000,000 to 0 and the scan counter from 9,999,000 to 0, and both designs run in the plain walk's time (PS 5.1, 5.2).
- **Not built:** the scratch kept the property only under the rule, and left main's own whole passes in place (once per host call, once when a request's budget runs out, once per failure, at a rest where a ring is broken, in `prune`). Turning those into withdrawals of what just stopped being awaited is leaf β's work and has never been run (PS 4.3 and its "Not built" list). Also not built: cutting together the waits that still end one at a time (several requests running out of budget at one path; a failed node's waiters level by level).

## 6. Sketch of approach

This section is a starting form. What must be true is in the leaves' signals (section 11), the scenarios (section 10) and the designs file; a leaf may build it another way provided each of those passes as written.

### 6.1 Two seams

- **The walk's decision** (`confirm.rs::Walk::decide`) becomes "re-check", with one case kept (decision D4).
- **One function**, "does a demanded path wait on this node", owned by the wait relation (`waits.rs`). Four places ask it: the start of a section (the `Ask::Exclusive` arm of `Executor::advance`); the start of a body (`Executor::miss`, the only caller of `Executor::start`); the re-check, for a reader, of an entry that already waits (`Executor::recheck` with `current == false`); and ring-breaking, per lookup.
- **One operation**, "this node and everything waiting on it wait for a demanded path": their work is withdrawn with whatever only they had pulled, and each inherited entry among them is deferred in the walk, which marks its readers.

The node whose turn it is (the code's "current entry" of a walk) may start its own body with no demanded path waiting. That is not a costly step. It holds only while its walk is not paused (decision D5).

### 6.2 Where the code lives

| File | New or existing | Owns | Leaves |
|---|---|---|---|
| `src/waits.rs` | existing, 109 lines | The wait relation, seen from both ends; its mutators hand back what stopped being awaited | β |
| `src/waits/demanded.rs` | new, a child of `waits.rs` | For each awaited node, the one thing it hangs from; spreading and repair | β |
| `src/requests.rs` | existing | What each request wants, still the one owner; its mutators tell the wait relation | β |
| `src/executor.rs` | existing, 2,145 lines | The withholding points and the set-aside operation; the whole-pass functions go; `prune` asks a count per snapshot | β, γ |
| `src/confirm.rs`, `src/confirming.rs` | existing | The walk without its loop over readers; what waits; the one test "the node whose turn it is, on a walk that is not paused" | γ, δ, ε |
| `src/index.rs` | existing | `Index::unkeep` reports every unconfirmed entry that leaves, not only one that is back-read | γ |
| `src/cycle.rs` | existing | Rings handed back one by one, so that each can be judged whole (Q3) | γ |
| `src/counters.rs` | existing | The new counters | β, γ |

The forest goes behind `Waits` as a child module, so that `Waits` stays one narrow interface with one statement of the property (code-quality heuristics 9 and 11). The mutators hand back what they loosened, in place of the scratch's watch mode (heuristic 7). `executor.rs` is past the 2,000-line alarm already. By a seat's estimate from the scratch diffs, leaf β is about neutral in it and leaf γ adds about a hundred lines; each leaf states the file's length before and after. No move out of `executor.rs` is attempted here: the candidates are all functions over the executor's private fields, and moving them is stitching, not a module (heuristics 13 and 14). Task #12101 owns the partition.

### 6.3 What leaves main

- `Executor::awaited_work`, `drop_work_not_awaited` and `drop_unwanted_work`, the whole pass every drop makes today (leaf β).
- The loop over readers in `Walk::decide`, for every entry that is not a child a running body declared (leaf γ). `Walk::as_it_was_before`, `Walk::as_it_was`, the fields `altered` and `changed`, and `Requests::demands` stay, for the one case of decision D4.
- From the branch `task/11515`: nothing is kept.

## 7. Decisions

### 7.1 Ruled by Leo

Section 2. In one line each: the rule; Drop first with a gate for Keep; costly steps are what tests count; the counter is "cheap parts run that nobody came for" and such a part is charged to no request; main's growth is a defect; the two passes are removed.

### 7.2 Decided here

**D1. Task #11515 is rewritten as the leaf that lands the rule (leaf γ); it is not superseded.** Its number is cited by the skill records ("Reader-first at every depth (#11515): when it lands…"), by tasks #10926, #11506, #11514, #11941 and #10575, and it will be cited by the contract's Part C. Rewritten, every cite stays true and task #11514's edge does not move. *Cost:* its description and details are replaced whole (the details still say to land the 2026-12-09 sentence word for word); its open review defect describes the search that does not land and is closed as moot; its recorded plan and routing history describe another task.

**D2. Task #11524 is adopted as leaf β.** It is an open task for the same defect on main: every drop makes a whole pass over demanded work, and `prune` walks it again each turn. Its acceptance (a counter that sees those walks, and a growth test) is this PRD's too. *Cost:* its text is replaced and its scope grows from three declared files to the wait relation and its callers, so it plans again from nothing.

**D3. The property lands before the rule.** Main never holds a walked form of the test or a whole pass per wait. *Cost:* until leaf γ, leaf β must count the node whose turn it is as wanted, as `Executor::needed` does today, and γ then takes that away: a few lines built to be removed.

**D4. How a child a running body declared, and its declarer, are taken under the rule is settled by leaf γ under test, starting from main's test.** On main `Walk::decide` asks, for such a child, whether its declarer read anything not yet known to be as it was before declaring it, and either re-checks the child as declared by that reader or defers it to its declarer. Three forms are known and none is measured with the rule as it lands:
- *Main's test kept.* A critic traced that under the rule a declarer nobody demands can then be set aside at a deferred child, so that declarer and child both wait and the declarer is re-checked and resolved a second time when its reader comes; an always-re-check walk has no such cost.
- *The child decided like any other entry.* That makes every reader of an untouched declarer dirty, which `inherited_children::an_edit_inside_a_call_with_n_children_costs_work_independent_of_n` is there to catch (read on main; not run).
- *The first attempt's search,* which is what the scratch ran and which does not land.
What must be true, whichever form: every answer as fresh; the `inherited_children::` tests keep their bounds; the designs with declared children meet theirs (the designs file: contract Example 7's shape, a count under a branch left, and the two designs of group F on declared children); no costly step for a declared child nobody demands. *Stop rule:* if no form meets them, leaf γ brings the measurements to Leo. Task #11140 already asks whether main's test can go; it keeps that question.

**D5. The cheap part of the node whose turn it is is allowed only while its walk is not paused.** `Confirming::current` already leaves a paused walk out; the rule uses that form. `Executor::unwanted` is not changed by this PRD: making it rest on the same test is part 5 of task #11941, where Leo ruled the fix lands ("Fold into #11941 (Recommended)"). So after leaf γ, when a budget ends a snapshot's last request, no body starts for its walk; one path and two lookups may still be done until #11941 lands (CL section 7, case A). A critic traced the state where `unwanted` says "wanted" and the rule says "not allowed" and found no wrong state: the path and the lookups are done and the body start is withheld.

**D6. The debug mode's re-run of a body needs no gate.** `rerun.rs` starts a section only where the first run's record has the same section (`Rerun::replay`), and the first run took it under the rule. A re-run has no request behind it, which is main's behaviour today (read on main by two seats; not run). Sentence R7 says so; scenario 13 holds it.

**D7. `cx.previous` and `cx.keep` need no change.** The pointer to "last time" is written only for a final answer (`Indexes::file`, `Indexes::confirm`), so nothing a dropped body kept is visible to a second run (read on main by two seats; not run). Scenario 12 holds it.

**D8. Readers of a waiting entry are a leaf of their own (δ), with a stop rule and a stated end either way.** It is argued and not built. Two critics each found wrong answers in a wording of its mechanism, so the leaf states outcomes only, with a design for each fault found.

**D9. The repair of task #10926 is leaf ε, after γ and δ, and the rule does not depend on it.**

**D10. One new counter for the core's own work between bodies, "bookkeeping steps", counted where the wait relation and the walk's sets are read, not at each call site.** No existing counter changes what it counts. So a whole pass or a scan cannot come back unseen, and a later loop cannot forget to count itself. This matters: both costs Leo asked to have removed were invisible to index entries touched. On the two designs that showed them it read the same with and without each cost (22,005 on one design and 22,007 on the other; PS 5.2).

**D11. The tests pin today's growth before any rule lands.** Leaf α puts every adverse design in the merge gate. Where the tree does not meet a design's bound, the test asserts the growth it shows and names the task that owns it. The leaf that fixes it flips the test and deletes none. The crate already does this for one walk (`gate.rs`: `.failing(&[Rule::R4, Rule::R6])`). Where a design's cost shows only in bookkeeping steps, α asserts answers and the leaf that adds the counter adds the bound.

**D12. A sentence enters the contract with the change that makes it true.** Leaf α carries two, leaf β one, leaf γ the rest.

### 7.3 Ruled by Leo with this PRD, 2026-12-15

Put to him in two dialogs after the draft and its critics' findings. The option wording is this session's; each pick is his. The questions as put, with the worked example of Q2, are in this session's record.

**Q2. A body that a request started, and that no demanded path waits on any more, while other work nobody demanded still waits for it: "Drop it at once (Recommended)".** It is dropped at that moment, and what waited for it waits for a demanded path. The body of the node whose turn it is is excepted (S5, A15). The smallest case: `x` is a call that reads a shape `a0`, then declares a child `c` and reads it; `e = if sel then x else est`; `top` reads `e`; a request asks for `c` and for `top`; an edit sets `sel`. `x`'s body starts for the request and waits for `a0`'s section; the walk's turn comes to `e`, whose own body starts and waits on `x`; `a0` is delivered, `x` declares `c`, and `c` stops waiting on `x`. Now only `e` waits on `x`, and `x` is dropped. When `top` comes for `e`, both run again from the start. *Cost he was told:* in that case `x` and `e` run twice and `x`'s path is charged twice to the request. *Not taken:* letting `x` run on to its next costly step, which is what the scratch does. So this choice is not built. The known limit of 2026-12-14 (a call that the core answers again "is not dropped as it declares that child. It runs to its end") is not reversed: there the call is the node whose turn it is. The rule itself narrows it: such a call now stops at its own first section, if it has one.

**Q3. A ring of waits that only cheap work reaches: "The ring waits whole (Recommended)".** Where no demanded path waits on any node of a ring of lookups, nothing is made to miss and no body starts; every node of it waits for a demanded path. Decided ring by ring, before any ring is acted on (A13). *Not taken:* making the lookup of the node whose turn it was miss first. Not built: the scratch follows the order of path keys.

**Q4. Is "heavy work goes in a section, or in a child node" a duty on a kind's author? "A consequence for now (Recommended)".** The contract says what happens (H2 of A14) and adds no duty. The question is handed, by a note, to the design of the geometry and compute kinds (milestone #10611).

**Q5. Task #11941 waits for the rule: "Yes, add the edge (Recommended)".** The edge #11941 on #11515 was added the same day, with a note in #11941's details.

**Q6. Hold task #11524: "Hold it now (Recommended)".** The edge #11524 on #11515 was added the same day. It is a hold: it is removed when #11524's text is replaced as leaf β, and #11515 then comes to depend on #11524.

**Q7. What "cheap parts run that nobody came for" counts: "Wide: all of them (Recommended)".** Every body a confirmation started for a node that, in the end, nobody came for, whether it was dropped before a costly step or ran to its end because it needed none (A3). *Cost he was told:* it is not built or measured, and it adds one more unbuilt thing to the largest leaf. *Not taken:* counting only the bodies cut short. What the counter does not count: store lookups and paths resolved by a cheap part, which the growth tests bound; and a body dropped under Q2 that is never wanted again, which is work a request started and stopped needing.

**Q8 and Q9. The consumer exception, and the changes to other tasks: "Both (Recommended)".** The basis granted to the parent plan extends to this one (section 4). At decomposition task #10926 is promoted out of the follow-up holder, and tasks #11506, #11140 and #11049 each gain an edge on #11515 (section 9).

### 7.4 Approved by Leo, 2026-12-15

Asked for the two things still his, the contract wording and the plan as a whole, he answered: "Approved".

**Q1. The contract text.** The amendments file, in five groups, is approved word for word as it stands. One smaller thing was asked inside it: whether R8 states the order in which kept nodes are taken, or leaves it out. The text as approved states it. One clause is still owed and not yet worded: the case S3 needs for a lookup made to miss on a broken ring, which leaf β brings to him.

**The plan as a whole.** Approved. It was decomposed the same day (section 11).

## 8. Tests and standing checks

Leo ruled that they count costly steps, not body starts. "On main" was read at `88dbfa2baf`.

**Words.** The four standing checks are project skills over `crates/reify-eval-core` (`.claude/skills/eval-core-*/SKILL.md`). The snapshot-function check walks sessions of small design families and judges each step. Its run checks are numbered R0 to R7 (which bodies ran) and its other checks P0 to P9 (answers, work, events); a family asserts some and counts the rest.

**The reader-first tests that count body starts.** On main, four tests of `inheritance.rs` assert that `Counters::body_runs` of an inline toy kind (`inheritance.rs::Big`) is unchanged, and `inherited_children.rs` does the same with `Fea`. Under the rule the body starts and stops before its section. Leaf α gives both kinds a section on a resource that counts its runs, and makes the assertions read sections started and the resource's own count. That is expected to change no verdict on main, since where no body starts no section does; it was measured for `Big` on the scratch tree (CL 3.5) and not for `Fea`. If a verdict moves on main, that is a finding to report, not a test to adjust.

**The run checks under the rule (leaf γ).** What must be true:

1. A check may excuse only what the rule's stated exception allows: a body started and dropped for want of a demanded path; a path resolved, a store lookup made or a result filed by the cheap part of a kept node that read something changed and that nobody came for; and the second resolution and second start of a node that waited and was then wanted.
2. It may excuse no section. R6 and P7, which judge boxes made, are unchanged; they are the checks that would catch a costly step for a branch just left.
3. Whatever a check excuses is bounded from the reference meaning, in every family that asserts the check, and not only reported by the core: the reference says which kept nodes of the old snapshot read something changed, and no more may be excused than those nodes account for. A count the core keeps may say how much was done; it may not be the only limit on it. Otherwise a body the rule wrongly dropped while a demanded path waited would be counted, excused and run again, and every check would stay green.

What that means for each check that sees the rule today:

| Check | Counts on main | Constraint the leaf must meet |
|---|---|---|
| R3, no body dropped while no demand was taken away | bodies started less completed less alive, judged after every step | It needs, per kind and readable at any instant, the bodies dropped for want of a demanded path. The ruled counters are counted only when the matter is settled, so they cannot serve. The leaf adds the instant count as a test instrument and asserts, once every walk on the snapshot has ended, that it equals the bodies run twice plus the bodies cut short that nobody came for (the narrow counter, or that part of the wide one) |
| R4, the bodies needed, each once | started = completed = filed = what a fresh evaluation files | "Started" leaves out the same bodies. "Filed" must allow a result filed by a cheap part with no costly step for a node nobody came for |
| R1, nothing filed that no fresh evaluation files | results filed against a fresh core's | The same allowance |
| P8, work follows the change | paths resolved against a bound from the reference meaning | The bound is in paths, and one cheap part can resolve N paths. The allowance must come in paths, from the reference meaning: the kept nodes of the old snapshot that read something changed and are not in what the new demand keeps |
| "Nothing read changed, nothing done" (in `work.rs`, beside P8) | no path resolved, no body run and no store lookup where nothing the demand reads changed | Under the rule a kept node that read something changed gets its cheap part even where nothing the new demand reads changed, if it is still kept when the walk starts. The leaf establishes whether it is, and re-bases the check from the reference meaning if so (a critic's trace; not run) |
| R7, a solve runs as often as its family says | solve bodies started after an edit, against a fixed number | An edited solve's body may start a second time (G1c). Never reached in a scratch run; whether it moves is not known |

Which form each allowance takes is leaf γ's to settle by building, under the three things above. R0, R2, R5 and P4 were not seen to move in any scratch run; that they do not is not shown. Task #10573, which is in flight, changes what "results filed" means for R2 and R4; leaf γ writes against whichever meaning is on main when it plans.

**The family "a picker leaving an arm over a shape".** On main it is the one walk required to fail (`.failing(&[Rule::R4, Rule::R6])`), its design is `Design::PlainWithADeepBranch`, and P7 and P8 do not judge it. Leaf γ makes it a plain family judged like any other, removes the required failure and the design case, and adds a family with the shape two reads down and one with it three reads down.

**Not measured on main's tree.** The 25 tests that failed on a count under the scratch were measured on the tree of `task/11515`, not on main: 16 of them exist on main, one with a different expectation, and nine exist only on the branch. Main has since gained 10 gate walks and 10 wider walks that no scratch ran. R1 and R4 were never reached in a scratch run, because R3 or P8 failed first in the same walks. So which of main's tests move under the rule is inferred. The 76 wider walks (41 + 18 + 17 ignored tests) run in no merge gate, only in the offline lane; leaf γ runs them by hand before it asks for a merge, as the skill records require of any change to a rule, and that run is evidence, not a gate.

**The four skill records.** Each leaf that changes a function a record names does what that record's "When a change is intended" says, in the same change: runs the check, re-applies the "Shown to fail" rows for the functions it changed, and updates the coverage record. The no-extra-work record's line "Reader-first at every depth (#11515): when it lands, assert R4 and R6…" is done by leaf γ. Its finding "Reader-first is applied one read deep" and the snapshot-function record's "A finding the walk records" become provenance.

## 9. Seams with other work

Open tasks that name the files this plan touches, from a lookup of `metadata.files` on 2026-12-15: about fifty, of which twenty name `executor.rs` and seven `confirm.rs`. The orchestrator's file locks order them; an edge is added only where the text of one rests on the other.

| Task | What it is | What this plan does |
|---|---|---|
| #11515 | The first attempt, held by esc-11515-4 | Rewritten as leaf γ (D1) |
| #11524 | Dropping and pruning grow quadratically | Adopted as leaf β (D2) |
| #10926 | Re-check of an unchanged aggregate; held by the follow-up holder #10376 | Rewritten as leaf ε. Promoted out of the holder at decomposition (Q9) |
| #11514 | Long sessions for the snapshot-function check; depends on #11515 and #11941 | Its edge on #11515 stays. A note in its details: what landed, and that the family it names is judged plain after γ |
| #11941 | A lookup that waits for a run at its own key; contract sentences for known limits | Its edge on #11515 is added (Q5), with a note in its details. A message to the session that owns its text (team-reify-11607-213701), which is to add the "RECONCILED" line its text asks for. One thing for that line: under the rule a call that the core answers again no longer "runs to its end" if it has a section of its own; it stops there |
| #10575 | Scheduling and budgets; behind #11941 | A note. Leo picked "Count it, in #10575 (Recommended)" on 2026-12-14; the option, in that session's words, was that work done while confirming "counts against the requests it is done for". Under the rule that holds for work on a demanded path, through the wait relation. A cheap part is done for no request and is charged to none (Leo, 2026-12-15, "Agreed."). Its text's account of `Walk::decide` testing each reader no longer describes the walk. B1 of A12 goes beside its sentence in 7.6 |
| #10551 | Milestone: the session-layer PRD | A note: its item 27, parts (a) and (d), rest on the walk as built, by #11941's text |
| #11516 | A fingerprint of the core's state (48 files) | No edge. A note: the state grows by what each awaited node hangs from, the walk's waiting set, the record of bodies dropped for want of a demanded path and, after leaf δ, which readers are held back and why. Its own text says to describe whatever has landed |
| #11506, #11140, #11049 | Tests or simplifications for rules of the walk; held by #10376 (for #11140 and #11049 as CL's reader found them; re-read at decomposition) | Each gains an edge on #11515 and a note. #11506's frontier survives only inside the test of D4. #11140's question about `Walk::defer` and `Walk::passed_over` is answered: under the rule deferring is how a node waits, so both are reached; it keeps the question of D4. #11049's stall deferral is part of how a set-aside node leaves the walk |
| #12070 | Narrowed demand | Untouched. Its design is in the bench, pinned to it |
| #10573, #10574 | Ownership and trimming; freshness | Both edit `executor.rs` and `requests.rs`. No edge: locks order them, and each leaf plans against main as it then is. See section 8 on "results filed" |
| #11889 | The debug mode's sampled re-runs | A note: `Reruns::sample` counts every body start, so a cheap part takes a sample slot, and one that is dropped wastes it |
| #10577 | Section 11 at size | A note: G1 and G4 change with leaf γ |
| #10611 | Milestone: design of the geometry and compute kinds | A note: Q4's answer, and that its plan owes the Keep decision a look at its first costly kind (leaf ζ) |

**The checklist carried from the measuring session.**

1. *#11514's edge.* Stays on #11515 (D1).
2. *#11941's repair of work done after a budget ends a request.* It is written against the walk's current entry. The rule keeps that notion and narrows what the entry may do. D5 keeps the two apart; case A shows them together.
3. *The known limit on a call answered again.* The counts of the session that shows it were the same under every rule tried (CL section 7, case B). The limit stands under either answer to Q2, by the text of S5 and A15, and is narrowed by the rule where the call has a section of its own. Scenario 17 holds the counts; if they move, the measurement goes to Leo before the leaf lands.
4. *The family "a picker leaving an arm over a shape" runs the picker twice in long sessions.* Known; #11514 declares it after #11515 lands.
5. *The budget rulings of 2026-12-14.* The row for #10575 above.

## 10. Boundary scenarios

Each is a session leaf γ lands as a test in the merge gate, unless another leaf is named. Each compares every answer told with a fresh core's, and asserts the rule's own promise.

**Facing a kind.**

1. A shape under a chain under a picker that leaves, at depths 1, 2, 3 and 10: no section starts, no box of the new side is made.
2. The same with the picker staying: the shape is made once; its cheap part runs twice, and the counter says so.
3. A costly child declared by a call, under a picker that leaves: the call's cheap part runs, the child's body does not.
4. A solve whose problem changes under a picker that leaves: no trial body starts and no section; its view closes with it.
5. A count that changes under a branch being left: no element body starts.
6. A kind that computes in its own body, under a picker that leaves: its body runs in full. This is the stated limit of H2, pinned so that it is known.

**Facing a host.**

7. A request that ends past a costly step: after it ends, no section and no costly body starts for the walk, and the held section is told it is cancelled.
8. A demand replaced while entries wait (narrowed, restored, then widened to a path under the branch that waited): answers as fresh; no section while the path is not demanded.
9. A walk taken over by a newer snapshot's walk while entries wait: the new walk takes them as changed again; answers as fresh.
10. A request with a budget of 2 paths is answered while more than 2 paths are resolved for the snapshot (B1); a request that comes for a waiting node is charged for the second resolution (B2).
11. Case A, a budget ends a snapshot's last request while the walk works: no section starts and no body completes for nobody; what remains until #11941 lands is stated in the test (D5).

**Facing the core itself.**

12. A body that reads `previous` and calls `keep`, dropped at a costly step, then run again for a demanded path: the second run sees nothing the first kept (D7).
13. A core built to re-run claimed bodies, with a costly node under a picker that leaves: no section starts for the branch in a first run, and a re-run starts only sections its first run started (D6, R7).
14. Two rings at one rest, one of them waited on by no demanded path, under each naming of the rings: the same counts, and no body starts for that ring (Q3).
15. The case of Q2, with one walk and with two going at once: the body is dropped when its last demanded path stops waiting on it, and runs again from the start when its reader comes.
16. A cheap node read by a cheap part from below gets no re-check of its own: answers right; the entries touched pinned as a known cost (CL 4.5).
17. Case B, a call that the core answers again: the counts as on main, except the index entries touched at step 6, which are 6, not main's 7, by Leo's ruling of 2026-12-25 (D4: an ordinary dirty entry is re-checked without a look at its kept readers).
18. (Leaf β.) A ring of three lookups, one of them wanted, under every order of the three keys: each body starts once. Main's `cycles::breaking_a_ring_of_three_cells_through_its_lookups_runs_each_cell_s_body_once` is one of those orders.
19. (Leaf ε.) The nine moves and closing probe printed in the ordering report's section 5.4, family "a picker beside a held shape", with the debug mode on: the debug mode re-derives every answer told.
20. The node whose turn it is declares a child that a request wants, and the child's body must start: the child's body starts, the declarer is not dropped there, and it goes on when the child answers. The same declarer with a section of its own after that read: the section does not start.
21. The node whose turn it is reads a node that is already being worked out for a request: it waits for it as any reader does, and nothing is dropped.
22. Two snapshots at once: a node waits on the first; the host opens the second, edited from the first; then the first's demanded reader comes for the node. "Cheap parts run twice" reads 1 and "nobody came for" 0, and the instant count of section 8 agrees.

## 11. Decomposition plan

Two leaves are tasks that exist and are rewritten (#11524, #11515), one is a held task rewritten and promoted (#10926), and four are new. The new ones were filed at decomposition on 2026-12-15: α #12117, δ #12118, ζ #12119, η #12120.

### 11.1 The leaves

**α. The bench: every adverse design in the merge gate.** New: task #12117.
- *Builds:* tests only. The toy kinds and every design of the designs file, in new files of `tests/eval_core/`, each with its `mod` line in `main.rs`; `toy::Work` gains sections started; the reader-first tests of `inheritance.rs` and `inherited_children.rs` read sections (section 8).
- *Signal:* the new tests run in the merge gate. Each asserts answers equal a fresh core's at every size, and its bound, or the growth main shows with its owner's task number (D11). No test is the slowest of its tier.
- *Contract:* the words "sections started" in the `core.counters()` line (A2) and the sentence "A body run is a body started, whether or not it reaches its end." (A3).
- *Depends on:* nothing. It touches no file of `src/`.

**β. Which work in progress is still awaited is kept up to date; work that is not awaited is withdrawn where it stops being awaited.** Task #11524, rewritten. Half of it is argued and not built (section 5.4).
- *Must be true:*
  - The kept property equals the reach from the roots after every change, rings included (a unit test over random changes; mutations of the repair make it fail). Until leaf γ, the node whose turn it is on a walk that is not paused counts as a root, as on main.
  - Roots and waits that end together are cut as one.
  - No function of `src/` builds the set of everything live requests wait on in order to drop work. The six places that do so today (`end`, `replace_demand`, `charge_resolution` on exhaustion, `end_outside`, `drop_work_if_unwanted` with its three callers, the tail of `break_rings`) act on what the wait relation hands back.
  - `prune` keeps an index while awaited work is on its snapshot (contract section 10; Leo's ruling on esc-10570-3) without walking the reach each turn. Its loud check `index::lost` stays, and runs only when `prune` drops an index. Any change to `prune` is mirrored in the test driver (`snapshot_function/driver.rs::Driver::prune` and `Driver::open`). These three are task #11524's own.
  - A lookup that ring-breaking made to miss stays wanted long enough for its body to start once. How long is settled by building: scenario 18 pins the count.
  - It changes no answer.
- *Signal:* the designs of group E marked β, in bookkeeping steps: task #11524's shape linear in N; K children ended before any turn linear in K and in the depth; K readers of a failing node linear; at most c steps for each demanded path on the designs of group A named there. The last design of group F is counted and pinned. Scenario 18. Every existing test of the crate and every walk of the four standing checks passes unchanged, with its counts above zero.
- *Stops and goes to Leo:* an existing test whose count of bodies, sections, lookups, paths or index entries moves, with the session, before any number in the test is changed. Main keeps some work alive until an unrelated pass happens to run (a restarted lookup; a ring cut off from every root), so a count may depend on that timing; whether any existing test does is not known.
- *Contract:* the words "bookkeeping steps" in the `core.counters()` line (A2), and its definition in the counter's doc comment (A3).
- *Depends on:* α.

**γ. The rule.** Task #11515, rewritten. The largest leaf, and one a critic could not split: "always re-check" alone fails the reader-first tests, and withholding alone has no consumer.
- *First step:* the rule is brought up on main's tree and every test that moves is listed against the rule's stated exception, before any test is changed. The scratch stood on another tree (section 12).
- *Builds:* section 6.1, with decisions D4 to D7; the counters of A3, the first in the wide reading (Q7), and the instant count section 8 asks for; `Index::unkeep` reports every unconfirmed entry that leaves, and whatever the wide reading needs to know of an answered entry that stops being kept; a ring no demanded path waits on waits whole (Q3); a body no demanded path waits on any more is dropped at once (Q2).
- *Signal:*
  - Every design pinned to this task meets its bound (the designs file, column "After γ"). No section and no body of another node starts for a branch left, at every depth and size.
  - Scenarios 1 to 17 and 20 to 22 pass.
  - What decision D4 says must be true of declared children.
  - The run checks are re-based as section 8 says, and the family "a picker leaving an arm over a shape" is judged plain with no required failure.
  - The two designs that showed the unseen costs: a branch left and then K entries decided, and N demanded readers leaving one deep branch, each with bookkeeping steps linear in each of its sizes.
  - Each counter is read off each scenario and equals its definition.
- *Contract:* every entry of the amendments file not carried by α or β. In `docs/prds/evaluation-core.md`, section 13.1, point 1 keeps its words and gains a pointer to this PRD.
- *Stops and goes to Leo:* a wrong answer or a debug-mode disagreement, with the printed session; a bound that cannot be met, with the measurements; a test that moves in a way the rule's stated exception does not explain; no form of decision D4 meeting what it says must be true; a counter whose meaning (A3) cannot be met. No bound is loosened and no check is weakened beyond section 8's three items.
- *Depends on:* α, β.

**δ. A reader of a waiting node is not touched until a demanded path comes for it.** New: task #12118. Argued, not built; two critics each found wrong answers in a wording of its mechanism, so only outcomes are stated here.
- *Must be true:*
  - A kept node that reads a waiting node, and is unresolved for no other reason, is not re-checked before a demanded path comes for it or the waiting node settles. A reader that a demanded path waits on is not held back.
  - Such a reader is confirmed only when every waiting node it read has settled unchanged and nothing else it read has changed since it was held back. Otherwise it is taken in its turn like any changed node.
  - It is never confirmed on a read whose content was never known: not when the waiting node is removed, not when the walk ends, not when a newer walk takes over.
  - Until it is confirmed it is unresolved for every test that asks, the test of a declarer (decision D4) and leaf ε's "below everything unresolved" among them.
- *Signal:* the designs of group C at their targets (N + c from 2N + 5; the plain figure plus c from 3N + 6; per chain cell once). The four designs of group F that name δ, each answering as fresh. Every answer as fresh, on the whole binary and the wider walks.
- *Stops and goes to Leo:* a wrong answer or a debug-mode disagreement, with the printed session.
- *Ends one of two ways:* it lands the change with those signals; or, if a target cannot be met with right answers, it lands no change to `src/`, re-pins the designs of group C at leaf γ's figures as a known cost of the first version, and records its measurements in leaf ζ's details. Either way it closes.
- *Depends on:* γ.

**ε. An untouched entry below everything unresolved is taken as it was.** Task #10926, rewritten.
- *Must be true:* an inherited entry that is not changed and lies below every node that is changed, waiting, marked by leaf δ or being worked on is confirmed without reading under it. An answered entry never rests on a read that can leave the index unconfirmed. The debug mode re-derives every such answer and can disagree with a wrong one. A read of a node's declared children always comes with a read of the node, asserted. The guards for back reads are complete, with a test that tries to break them.
- *The open question it settles:* whether waiting entries may be left out of "everything unresolved". With them in, the repair's gain is lost while anything waits. It is argued sound for forward reads and not examined for back reads (CL 3.8). The default is that they stay in. They are left out only with a proof, and with a test that tries to break it; with a counter-example, or with neither, they stay in and the designs of group D stay pinned with the reason.
- *Signal:* the designs marked ε in groups A and D, each at the column the answer to the open question gives. Scenario 19.
- *Contract:* none expected: 4.4 already says "An entry is confirmed once nothing it could depend on remains to be checked". R12 stays whatever the leaf finds (it has a second case). If the leaf needs a sentence, it is Leo's.
- *Stops and goes to Leo:* as γ.
- *Depends on:* γ, δ.

**ζ. Decision gate: keep a body where it stood?** New: task #12119; a gate for Leo, no code.
- *Fires* when γ and δ have closed.
- *Shows him:* the cheap-part counters on every growth design and across the standing checks; whether a costly real kind runs on the new core yet; what δ measured; what Keep costs in state (a map of kept steps with an owner and stated invariants, one place that sees a waiter arrive, a bound on what a kept body holds, a rule for rings, the charge for a kept node's path); the text Keep changes (the "If Keep is chosen later" marks of the amendments file); and that the kept version as scratched left a body alive after its snapshot's last request ended (CL section 7, case A) and was quadratic where many nodes wait on one kept node (PS 5.3).
- *Choices, each of which closes the gate:* stay with Drop; build Keep, by a PRD of its own; or decide on real kinds. In the third case a successor gate is filed before this one closes: it depends on milestone #10611, its text says to leave its escalation open until that milestone's plan exists and then to move its edge onto the leaf that lands the first costly kind, and the contract's Part C entry is pointed at it.
- *Depends on:* γ, δ.

**η. Close.** New: task #12120. Sets this PRD's status to its terminal value with the landed task ids, as the project's PRD rules require.
- *Depends on:* every other leaf.

### 11.2 Order

α first, beside anything. Then β, then γ; δ; then ε and ζ. β, γ, δ and ε all edit hot files of the crate and are serialised by their edges and by the file locks.

### 11.3 What becomes of task #11515 and escalation esc-11515-4

At decomposition, after Leo approves: task #11515's description and details are replaced by leaf γ's text, with his rulings at the head of the description; its edges on α and β are added; its open review defect is closed as moot. Then esc-11515-4 is resolved as ruled by him, quoting his words, with the action that cuts its branch afresh from main, so that nothing of `task/11515` is carried. The three scratch worktrees under `/home/leo/src/reify-adhoc/` are removed once the leaves are filed, and the unmerged branches left.

### 11.4 What decomposition owes

The edges and notes of section 9. The message to the session that owns #11941's text. Q6's hold on #11524, removed when its text is replaced. The capability manifest and its sidecar, as the PRD skill requires at decomposition. The manifest as committed is `docs/prds/evaluation-core-one-cheap-look.capability-manifest.md`, with the bindings below made exact. Its bindings in draft:

| Leaf | Capability | Bound as |
|---|---|---|
| α | Sections can be counted by a test | on main today: `Counters::sections` (section 12) |
| α | The toy kinds and the designs | built here |
| β | The wait relation says which work is still awaited | built here (`waits/demanded.rs`) |
| β | No whole pass to drop work | absent after: `fn awaited_work`, `fn drop_work_not_awaited` in `src/executor.rs` (both present on main today) |
| β | The counter "bookkeeping steps" | built here |
| γ | The walk no longer loops over readers for an ordinary entry | built here; behavioural cover: the designs of groups A and B |
| γ | No walk is required to fail | absent after: `.failing(` in `tests/eval_core/snapshot_function/gate.rs`, and `PlainWithADeepBranch` in `family.rs` (both present on main today) |
| γ | The cheap-part counters | built here |
| δ, ε | The flipped designs | built here; each depends on γ, which builds what they change |

## 12. Preconditions, and what was verified

Read on main at `88dbfa2baf` by a seat, spot-checked by the lead, and checked again by a fact-check seat.

- `Counters::sections` exists and is counted at the one place a section starts for a body (`count_section`, in the `Ask::Exclusive` arm of `Executor::advance`). Contract 2.4 does not list it.
- `Executor::start` has one caller, `Executor::miss`. `Executor::recheck` is called with `current == false` from `ensure` (twice) and `recheck_as_declared`.
- `Executor::drop_unwanted_work` has five callers and `drop_work_if_unwanted` three; each makes the whole pass.
- `Index::unkeep` notes a leaving unconfirmed entry for the walk only if it is back-read.
- Main has no scan of waiting entries at a decision; that came with a scratch rule. So "no scan at a decision" is a property to hold, not a removal.
- The sectioned toy kinds `Shape` and `Measure` exist (`toy.rs`); the inline `Big` and `Fea` are the ones the reader-first tests use. `deep_branch.rs` is on the branch only.
- A new module in the existing `eval_core` test binary needs only its `mod` line in `main.rs`; a slow one also needs a `nextest.toml` block.

**Not verified, and who carries the risk.** The rule has never been run on main's tree: the scratch stands on `task/11515`, whose merge base with main is `8891483d19`, and main has since changed 19 files of `src/` (`cx.previous`, `Core::reads`, `Entry::declared_child`). The measurements are taken to hold in shape, not in constants. Leaf γ's first step and its stop rules carry that risk.

## 13. Design invariants

Walked against `docs/legibility/design-invariants.md`; advisory at this stage.

- *Nothing vacuous and unowned.* Every pinned growth names its owner (D11). The stated limit of scenario 6 is pinned and named, not silent. The second version is owned by a gate.
- *Module cycles only shrink (INV-ARCH-1).* `waits/demanded.rs` is a child that imports nothing upward. Each leaf runs `python3 scripts/assert-module-scc.py check` before asking for a merge, as the parent plan requires.
- The families on silent failure, angles, declared surface and kernel seams do not bear: no language surface, diagnostic or kernel is touched.

## 14. Open questions (tactical; decided by the leaf named)

- The sizes of each growth test, chosen by measuring so that no test is the slowest of its tier (α).
- Whether the roots stay with `Requests` and the wait relation holds a derived mark, or the want relation moves into the owner of the property. The first touches fewer call sites; the second is one copy fewer (β).
- How long a lookup that ring-breaking made to miss stays wanted (β; scenario 18).
- Whether the test at a costly step is asked on every snapshot or only on one being confirmed. The contract promises only the second (γ).
- The form of each allowance of section 8, and of the instant count (γ).
- Which closure makes an answered entry safe: confirming an entry at the moment it would leave the index under an answered reader, confirming the whole cone under it, or guards the debug mode can check (ε).

## 15. What is measured, what is argued, what has been reviewed

- **Measured, on the scratch:** every figure of sections 5.2 and 5.3, and of 5.4 where it says so; the test results cited in section 8; cases A and B.
- **Read on main, not run:** section 12; decisions D4, D6 and D7; the cost of deciding a declared child like any other entry.
- **Argued, not built:** leaf β's withdrawals in place of main's whole passes, and how long a restarted lookup stays wanted; how a declared child and its declarer are taken under the rule (decision D4); leaf δ whole; in leaf ε, that waiting entries may be left out; what Leo ruled on Q2, Q3 and Q7 (drop at once; the ring waits whole; the wide counter); the allowances of section 8; the designs of group F.
- **Reviewed:** two critic passes and two checks of fact. The first critic found five blocking faults and twelve major ones in the first draft; all were answered in a rewrite. The second critic judged fifteen of thirty findings closed outright and the rest partly, and found two more blocking faults (which node a body-start step is judged at; leaf δ's mechanism) and ten major ones. Those are answered in this text by narrowing it: the contract sentences now state outcomes, and the mechanisms the critics broke (the restarted lookup, declared children, leaf δ, the counters' events, the checks' allowances) are left to their leaves as what must be true, a test and a stop rule. **That last fold has had no reader but its author.** Leo approved the plan and the wording on 2026-12-15 with that stated to him. It changed R2, R3, R4, R8, R10, R11, S2, S4, S5, A3, A4, A5 and G4 of the amendments file, decision D4, what was put to Leo as Q2, Q7 and Q9, section 8's third item and three rows of its table, scenarios 18 and 20 to 22, leaves β, δ, ε and ζ, and the designs file's constructions and group F.
