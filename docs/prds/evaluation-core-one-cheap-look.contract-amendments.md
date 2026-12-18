# Evaluation core contract: text proposed with the PRD "a costly step waits for a demanded path"

**Status:** Approved by Leo on 2026-12-15 ("Approved"), word for word as it stands below. Nothing here is in the contract yet. Only Leo changes `docs/evaluation-core-contract.md`: each entry lands, word for word, in the task that carries it (the PRD's section 1 gives the task of each leaf), and a change to any "Proposed" text below is his. The same day he ruled the three choices this text depended on (questions Q2, Q3 and Q7 of the PRD); the text carries his choice in each place and says what was not taken. **One clause is still owed to him:** entry A6, sentence S3.

This is the second part of `docs/prds/evaluation-core-one-cheap-look.md` (the PRD). The PRD says what is built and in what order; this file holds the contract text, so that it can be read and approved sentence by sentence. The third part, `…one-cheap-look.designs.md`, describes each design named here in brackets.

**How to read an entry.** Each gives the section, the text as it stands on main (`88dbfa2baf`; every "Now" text was checked character for character by two readers), the text proposed, what the rule makes false or incomplete in the old text, and three marks:

- **Carried by:** the leaf of the PRD that puts the text into the contract (the PRD's section 1 lists the leaves). A sentence lands with the change that makes it true, never before.
- **Depends on:** a choice Leo ruled on 2026-12-15 (Q2, Q3 or Q7 of the PRD's section 7.3), or neither.
- **If Keep is chosen later:** what the sentence would become if a body that stops at a costly step were kept where it stood (the decision gate of leaf ζ). It is there so that the gate can show what Keep costs in text.

**The words used.** No proposed sentence uses "Drop", "Keep", "cheap look", "current entry" or "set aside". Five phrases are defined once and referred to elsewhere:

| Phrase | Defined in | Entry |
|---|---|---|
| a demanded path **waits on** a node | 4.1 | A6, sentences S3 and S4 |
| a **costly step** | 4.4 | A9, sentences R2 and R3 |
| a node's **cheap part** | 4.4 | A9, sentence R4 |
| the node **whose turn it is** | 4.4 | A9, sentence R8 |
| a node **waits for a demanded path** | 4.4 | A9, sentences R11 to R14 |

**Measured, and where.** "Measured" means on the scratch build of the rule (never merged), with toy kinds, as reported in the reports the PRD's section 2 names: CL (the rule as built), PS (the two passes removed), DD (the design document Leo ruled from). The scratch stood on another tree than main; the PRD's section 12 says what that leaves unverified.

---

## Group 1. The rule itself (4.1 and 4.4)

### A6. 4.1 Demand

**Now:** "A demand is a set of paths, each with a priority. It is given with each request and is not part of a snapshot. Nothing is evaluated that is not demanded or read by something demanded. Once nothing demanded waits on a running body any more, it is not evaluated further: it is dropped (section 10), and if it is wanted again its body runs again from the start (2.5). Leo ruled so on 2026-11-28, recorded in Part C. A demand may name a path that does not exist yet; resolving it is what creates it."

**Proposed:** the third and fourth sentences are replaced by:

- **S1.** "Nothing is evaluated that is not demanded or read by something demanded, with one exception: while the core confirms what a snapshot inherited, a kept node that read something changed may be re-checked, and answered again as far as its cheap part goes, before any demanded path waits on it (4.4)."
- **S2.** "What that cheap part reads is answered from the index or the store. A body that never needs a costly step is then run to its end and its result is stored; one that needs a costly step which may not be taken goes no further, and nothing of it is stored."
- **S3.** "A demanded path **waits on** a node when a live request is waiting for the answer at the node's own path, or when a node that a demanded path waits on is itself waiting for this node's answer: for example a body or a re-check for what it has asked to read, a path for its parent's answer, a lookup for a run it has joined."
- **S4.** "A read recorded in the snapshot inherited from is not such a wait."
- **S5.** "Once no demanded path waits on a running body any more, it is not evaluated further: it is dropped (section 10), and if it is wanted again its body runs again from the start (2.5). The one body that may run on is that of the node whose turn it is (4.4), as far as its cheap part goes; work that no demanded path waits on keeps no other body running." (Leo, 2026-12-15, question Q2: "Drop it at once (Recommended)". Not taken: letting such a body run on to its next costly step.)

**Why.**
- S1. The rule's one exception to "nothing is evaluated that is not demanded". The clause "a kept node that read something changed" keeps the exception inside the set G1 already bounds: without it a cheap part could run for any node. The clause "while the core confirms what a snapshot inherited" keeps a fresh evaluation exact.
- S2. Without its second sentence the text would promise that nothing is stored for a node nobody wanted. That is false for a body with no costly step: it runs to its end and its result is stored, as it is today.
- S3. The contract already uses "waits on" in 4.1, section 6 and section 10 without saying what it is. This is the property the core keeps up to date (PS 2.1). The three cases are examples: the executor has other waits (a lookup on what a stored record read, a node deferring to its path in another state, a path on the node that opened its view), and all count. **One case is owed:** a lookup the core has made to miss, to break a ring of waits that a demanded path waited on (7.7), must count for a while with nothing waiting on it, or its body could not start. How long is not settled (the last table of this file). Leaf β words that clause and brings it to Leo before leaf γ lands S3.
- S4. Without it S3 could be read through the reads recorded in the old snapshot, and then every inherited node has a demanded path, the branch just left included. That is the gap Leo asked about on 2026-12-09 before he approved the second clause of the sentence this text replaces.
- S5. Under the rule a body can have a waiter that no demanded path stands behind, so "nothing demanded waits" and "no waiter" are no longer the same thing (PS section 6, item 1). The sentence lets the body of the node whose turn it is go on past a child declaration whose child a demanded path waits on, so the known limit Leo ruled on 2026-12-14 (a call that the core answers again "is not dropped as it declares that child. It runs to its end", task #11941, item (h)) stands, with one change the rule itself makes: such a call now stops at its own first section, if it has one.

**Carried by:** leaf γ, all five. (Leaf β builds the property S3 and S4 define, but until γ the node whose turn it is also counts as wanted, so the definition is not yet exact.) **Depends on:** S5 on Q2, ruled; the rest on neither. **If Keep is chosen later:** unchanged.

### A9. 4.4 The reader-first bullet

**Now:** "- **The core never brings a node up to date on behalf of a reader whose earlier reads have changed.** It re-checks that reader first. Otherwise it would compute a branch the reader is about to leave: an FEA behind an `if` that has just gone the other way. An entry it passes over for this reason is removed from the index."

**Not landed, and replaced by this entry:** the sentence Leo approved for this bullet on 2026-12-09, "This holds at every depth: a node is brought up to date only where a chain of readers leads from it up to a demanded path, and each reader on that chain is sure to make its read again, because nothing it read before that read has changed." It was to land only with a core that kept G1. Under the rule he chose on 2026-12-15 it holds for costly steps, and R1 and R6 say so.

**Proposed:** the whole bullet becomes the following, in four paragraphs.

- **R1.** "**While the core confirms what a snapshot inherited, it takes a costly step only for a node a demanded path waits on (4.1).**"
- **R2.** "A costly step is the start of a section given to `cx.exclusive` (2.3), or the start of another node's body to answer a read or a child declaration. It is taken for the node whose section or body it is."
- **R3.** "A read answered from the index or the store is not one, however many a node's work makes and whatever re-checks it takes. Nor is a read of a node that is already being worked out for a demanded path: the reader waits for it as any reader does."
- **R4.** "A node's cheap part is what its work does before it needs a costly step that may not be taken: its re-check, its lookup, and its body as far as that point. For a body that never needs one, that is all of it."
- **R5.** "Without this rule the core would compute a branch its reader is about to leave: an FEA behind an `if` that has just gone the other way."
- **R6.** "It holds at every depth: for the node the `if` read, and for everything under that node."
- **R7.** "The debug mode's re-run of a body (5.6) is apart from this rule: it starts again only the sections its first run started."

Second paragraph:

- **R8.** "While a live request is on the snapshot, the core takes the kept nodes that read something changed one at a time, each in its turn, after everything its inherited answer read. It re-checks the node whose turn it is, whether or not a demanded path waits on it, unless that node is already waiting for a demanded path, or is a child a running body declared: such a child is confirmed only through its declarer (7.1)."
- **R9.** "Where something the node read differs, it is looked up in the store and, failing that, its own body is started."
- **R10.** "With no demanded path waiting on the node, that work goes only as far as its cheap part: a body that never needs a costly step runs to its end, and its result is stored like any other."
- **R11.** "Where it needs a costly step that may not be taken, the work is dropped (2.5), with whatever only it had started, and nothing of it is stored. The node then waits for a demanded path."
- **R12.** "So does an inherited entry whose re-check was dropped with that work."

Third paragraph:

- **R13.** "A node that waits for a demanded path is unconfirmed, and its content is not known. So a kept node that reads it cannot be confirmed either: unless a demanded path waits on that reader, or something the reader read earlier differs and takes it another way, it waits for a demanded path in turn."
- **R14.** "When a node that a demanded path waits on reads a node that is waiting for one, the waiting node is worked out from the start: it is re-checked and, where something it read differs, answered by the routine of 4.2, costly steps included."
- **R15.** "What it did before it waited is done again: its path is resolved a second time and, where its body had started, its cheap part runs a second time (G4)."
- **R16.** "A node still waiting for a demanded path is removed from the index once nothing keeps it, and at the latest when nothing is left to re-check or its snapshot's index is let go."

Fourth paragraph:

- **R17.** "So a cheap part can run for a node that turns out not to be wanted. That is the one exception of 4.1. The core counts the cheap parts that nobody came for, and those that ran twice (2.4)."
- **R18.** "On a ring of waits, 7.7 says what happens."
- Marker, in the form the kept-set bullet uses: "*(Leo's rulings of 2026-12-08, on decision gate task 11499, and of 2026-12-15, on esc-11515-4, Part C; he approved this wording on 2026-12-15. The text it replaces is in the amendment log.)*"

**Why.**
- R1 scopes the old headline to costly steps. "While the core confirms what a snapshot inherited" is there because the promise was measured only there.
- R2 follows the ruling as task #11515's record has it ("a cx.exclusive section or starting another node's body"; the record's wording, not a quotation of Leo). Its second sentence says which node the step is judged at, and it matters: when a node with no demanded path reads a node whose body must start, the question is whether a demanded path waits on the node read. If one does, that body starts for that path and the reader simply waits. If none does, the body does not start and the reader's work is dropped. This is what the scratch built (the test sits at the start of the body, `Executor::miss`), and a critic showed that a wording judged at the reader would drop the call of task #11941's item (h).
- R3. Without its first sentence R1 could be read as a bound on what a cheap part reads. It is not: one cheap part made about 2N store lookups where its body reads N stored nodes (CL 5.1; the design "N stored reads under a branch left"). The bound is on parts, not on their reads.
- R4. "Its work", not "its body": the point can be met by a lookup before any body starts. The second sentence is needed so that "cheap part" does not seem to leave out a whole body; R10 would contradict it otherwise.
- R6 takes the place of the 2026-12-09 sentence. The promise at every depth follows from S3 and S4: waits lead down through every reader that is making its read now, and through no other. R6 says it in the words of the finding.
- R7. A core built to check claims of determinism runs a sample of bodies again, with no request behind the re-run, and so starts sections for a node that is already answered. It starts only a section the first run took (`rerun.rs`, read on main), and the first run took it under the rule.
- R8. "One at a time, each in its turn, after everything its inherited answer read" is the order Leo chose ("plain bottom-up order"). It is what keeps the common edit at the cost of today's walk. The alternative was to leave the order out of the contract; then the growth tests would be its only guard. Leo approved the sentence with the order in it. "While a live request is on the snapshot": once a snapshot's last request has ended no node's turn goes on, so the allowance of S5 and A15 ends with it. "Already waiting": a node made to wait from below, before its turn came, gets no re-check of its own (CL 4.5). The clause on a declared child states 7.1's rule and no mechanism: how such a child and its declarer are taken is left to leaf γ (PRD decision D4).
- R10, second half. See S2.
- R11. "With whatever only it had started": the work a cheap part pulled, and nothing another node still waits on (PS 2.1).
- R12. Two measured cases. Where one body reads an untouched entry and a costly node in one read, the untouched entry's re-check is dropped with the rest and the entry waits, and its N readers after it (2N + 13 index entries touched against 11; CL 3.4, the design "One body reads an untouched entry and a costly node in one read"; the account of why is a critic's reading of the code, which the counters fit). And a changed entry that a cheap part reads from below, before its own turn, has its re-check dropped with that part and waits (CL 4.5). Without R12 the bound of A10 would cover neither, and R8's "already waiting" would have nothing behind it. Leaf ε may remove the first case (measured: 10); the second stays, so the sentence stays.
- R13. Worded to be true before and after leaf δ. As first built each such reader is re-checked as far as its read of the waiting node and then waits; after leaf δ a reader that is dirty for no other reason waits without being re-checked. "Or something the reader read earlier differs": such a reader is answered again and may never read the waiting node.
- R14, R15. Measured: a node that waited and is then wanted runs its cheap part twice (CL 5.1, 6.2).
- R16. "Once nothing keeps it": almost all leave before the walk ends, when the reader that kept them is answered again without reading them (CL 2.1, item 7). "Or its snapshot's index is let go": a walk whose last request has ended never comes to "nothing left to re-check".

**Carried by:** leaf γ. **Depends on:** R17's first counter on Q7, ruled wide; R18 points at 7.7, which carries Q3, ruled. **If Keep is chosen later:** R11 becomes "Where it needs a costly step that may not be taken, the work stops and is kept where it stands. The node then waits for a demanded path."; R12 goes; R14 becomes "…the waiting node goes on from the step it stopped at."; R15 goes; R17 loses "and those that ran twice". R1 to R10, R13, R16 and R18 are unchanged.

### A8. 4.4 The second bullet

**Now:** "- **An inherited entry is unconfirmed until the core has confirmed it.** The core works outward from every input that has changed since the entry was last confirmed, re-checks each kept node that read something changed, and goes on to that node's readers only if the node's content changed. An entry is confirmed once nothing it could depend on remains to be checked. Until then a read of it waits. "Kept up to date" in the routine above means confirmed."

**Proposed:** the second sentence becomes: "The core works outward from every input that has changed since the entry was last confirmed, re-checks each kept node that read something changed, as far as the rule below allows, and goes on to that node's readers only if the node's content changed, or if the node waits for a demanded path (below), since its content is then not known."

**Why.** Above a node that waits, the readers are marked although its content is not known (CL 2.1, item 4). This is where the rule gives up stopping early.

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

### A10. 4.4 The bound

**Now:** "So after an edit the work is bounded by the kept nodes that read something whose content really changed. One exception is honest to state: when a scope's or a collection's result changes, the core compares one declaration per child."

**Proposed:** "So after an edit the work is bounded by the kept nodes that read something whose content really changed, and by the kept nodes above a node that waits for a demanded path: those that read it, directly or through other kept nodes, up to what is demanded. Above such a node the core cannot stop where content is unchanged, because that node's content is not known until a demanded path comes for it. One more thing is honest to state: when a scope's or a collection's result changes, the core compares one declaration per child."

**Why.** Measured: N readers of one waiting value whose answer comes out the same cost 2N + 5 index entries touched where today's walk, run without waiting, stops at 3; K such values under chains of depth d cost K(2d + 3) + 2 against 2K + 1 (CL 4.1). The sentence names the set and no factor, as section 11 does ("for shape of growth and not for speed").

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

---

## Group 2. The growth invariants (section 11)

### A16. G1

**Now:** "- **G1. Work follows the change.** In a model of N parts, all demanded, change one input. Body runs, store lookups and index entries touched are bounded by the kept nodes that read something whose content changed, plus one declaration comparison per child where a scope's or a collection's result changed. Test cases, each at N = 100, 1,000, 10,000: one part's own parameter (no growth with N); a value that N parts read, changed so that an intermediate result stays the same (no growth); a root scope with N children gaining one member, and a collection going from N to N + 1 (at most N comparisons, and nothing under an unchanged child touched); N independent solve groups under one scope, one edited (one solve runs; the scope's planning node runs once, and the counters cannot see that its own work grows with the scope)."

**Proposed,** three changes:

- **G1a.** "Body runs, sections started, store lookups and index entries touched are bounded by the kept nodes that read something whose content changed, plus the kept nodes above a node that waited for a demanded path (4.4), plus one declaration comparison per child where a scope's or a collection's result changed."
- **G1b.** In the second test case, "(no growth)" becomes "(no growth where the intermediate result takes no costly step, or is itself demanded; where it takes one and no demanded path waits on it, it waits, and the N parts above it are touched)".
- **G1c.** In the fourth test case, "(one solve runs;" becomes "(one solve's trials run, once each; its body may start a second time, G4;".

**Why.** G1a as A10. G1b: with a costly intermediate value the walk cannot stop below the parts (CL 4.1; the design "N readers of one costly value, answer alike"); "no growth" stays true for a cheap one (CL 3.4). G1c: the test `inherited_view_openers::independent_solve_groups_fail_and_resolve_independently` counts 2 solve bodies where it requires 1, because the edited solve's cheap part runs twice (CL 6.2).

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** G1a and G1b unchanged; G1c returns to "(one solve runs;".

### A17. G4

**Now:** "- **G4. No work is repeated to wait.** A body that makes n reads runs once. The exception is the expression evaluator, which its adapter runs once per round of refs that could only be computed from earlier answers. That has its own counter."

**Proposed:** "- **G4. No work is repeated to wait.** A body that makes n reads runs once. There are two exceptions. One is the expression evaluator, which its adapter runs once per round of refs that could only be computed from earlier answers. That has its own counter. The other is a body that was dropped because it needed a costly step that might not be taken (4.4): if a demanded path then comes for its node, the body runs again from the start, so its cheap part runs twice and its path is resolved twice. That has its own counter too (2.4)."

**Why.** Measured (CL 5.1; 11 tests see it, CL 6.2). After an edit this is the usual case for a costly node that is wanted and is not itself demanded: its turn comes before its reader's.

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** the second exception goes and the bullet returns to today's text.

---

## Group 3. The counters (2.4)

### A2. The `core.counters()` line

**Now:** `core.counters()                            -> body runs per kind, store lookups, paths resolved, index entries touched`

**Proposed,** as it reads once leaves α, β and γ have landed: `core.counters()                            -> body runs per kind, sections started, store lookups, paths resolved, index entries touched, bookkeeping steps, cheap parts run that nobody came for, cheap parts run twice`

**Why.**
- "sections started": Leo ruled that tests and standing checks count costly steps, not body starts ("yes"), and section 11 is "Stated against the counters of 2.4". The counter exists on main (`Counters::sections`); the contract does not list it.
- "bookkeeping steps": the work the core does between bodies that no counter sees today, above all keeping track of which work in progress is still awaited. The option Leo picked as ruling 3.5 of the sort record (2026-12-07; the wording is that session's) says "the work the engine itself does between bodies is counted by one of the counters". It is also the instrument for the two growth tests he asked for: no whole pass at a wait, no scan at a decision. No existing counter changes what it counts.
- The two cheap-part counters: his rulings of 2026-12-15 ("Agreed." to a counter of its own; the counter he means is "cheap parts run that nobody came for").

**Carried by:** "sections started" by leaf α; "bookkeeping steps" by leaf β; the last two by leaf γ. Task #11941 adds a further counter to the same line; both stand. **Depends on:** the first cheap-part name on Q7, ruled wide, so the name stands. **If Keep is chosen later:** "cheap parts run twice" is always 0 and goes.

### A3. What the counters count

**Now:** "`evaluate` is the one entry point. A demand is a set of paths, each with a priority. The counters are part of the contract; the growth tests of section 11 are written against them."

**Proposed, in the contract,** appended in two steps:

- By leaf α: "A body run is a body started, whether or not it reaches its end."
- By leaf γ, after it: "So a body dropped before a costly step (4.4) is a body run; the costly work of a first run shows as sections started."

**Proposed, in the counters' own doc comments** (`crates/reify-eval-core/src/counters.rs`, where every counter's definition lives today; ruling 3.5 puts the definitions in design notes and makes a change to what a counter counts Leo's):

- **Bookkeeping steps** (leaf β). "How many steps the core has taken in its own bookkeeping between bodies that no other counter counts: each wait followed and each node visited to keep track of which work in progress is still awaited and to withdraw work that is not; and each entry or recorded read examined to decide what a confirmation does next, beyond those that index entries touched already counts."
- **Cheap parts run that nobody came for** (leaf γ). "How many bodies a confirmation started for a node that, in the end, no demanded path waited on and nothing a demand keeps rested on. A body dropped before a costly step and a body that ran to its end both count. Counted once the matter is settled, once each." (Leo, 2026-12-15, question Q7: "Wide: all of them (Recommended)". Not taken: counting only bodies dropped before a costly step, which is the figure the scratch measured.)
- **Cheap parts run twice** (leaf γ). "How many bodies were started for a node whose body had been dropped earlier in the confirmation of the same snapshot because no demanded path waited on its node, the host having taken no demand away."

These say what each counter means. At which events the core counts ("once the matter is settled": the node stops being kept, its walk ends, its snapshot's index is let go) is leaf γ's to settle under test, with the scenarios of the PRD's section 10 as the check; if the meaning cannot be met, the leaf stops and the measurements come to Leo.

**Why.** The first appended sentence states what `Counters::body_runs` already counts ("How many bodies of `kind` have been started"). Without it a reader takes "body runs" for completed work and reads a cheap part as a costly run; ten tests fail for exactly that reason under the rule (CL 5.3). The narrow reading is the figure Leo was shown (CL 2.5: bodies set aside less bodies started again). The wide reading is what the name says once R4 calls a whole body that needs no costly step a cheap part: it also counts the bodies that ran to their end for nobody. "A body started for a node no demanded path waits on", with no more, would be the wrong definition under either: it counts nearly every body a confirmation starts, though a demanded reader reads it a moment later.

**What the run checks need beyond these** is in the PRD, section 8: a count per kind that can be read at any instant, which these, counted when the matter is settled, are not. That count is a test instrument, like several counters the crate has today, and is not proposed for the 2.4 line.

**Carried by:** as marked. **Depends on:** Q7, ruled wide. **If Keep is chosen later:** "dropped" becomes "stopped and let go without going on"; "cheap parts run twice" goes.

---

## Group 4. Sentences that follow from the rule

### A1. 2.3 The comment on `exclusive`

**Now:**
```
    // Run a synchronous section that asks nothing of the core, with exclusive use of a
    // resource: a kernel, a solver library, a worker thread. Waits for the resource.
    // The section gets a small handle: cancelled, progress, emit, hold. None of them waits.
```
**Proposed:** after the second line, insert:
```
    // While a snapshot's inherited entries are confirmed, a section starts only for a node
    // a demanded path waits on (4.4).
```
**Why.** The interface says only "Waits for the resource". A kind's author would not learn that the section may not start, and that his body may be run again from the start. **Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

### A4. 2.5 First paragraph

**Now:** "A read waits until its answer is ready. The body is suspended, holding only its own state, and the executor runs other bodies meanwhile. No work is repeated."

**Proposed:** append: "There is one exception (4.4): while a snapshot's inherited entries are confirmed, a body that needs a costly step which may not be taken is not suspended. It is dropped, and if a demanded path comes for its node it runs again from the start."

**Why.** For such a body both "is suspended" and "No work is repeated" are false. "Which may not be taken" confines it to 4.4's rule: without it the sentence would allow dropping any body at any section. **Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** becomes "…the body is suspended there until a demanded path waits on its node, or is dropped when its node is removed from the index"; "No work is repeated" then stands with no exception.

### A5. 2.5 "Cancelling a body is dropping it"

**Now:** "- **Cancelling a body is dropping it.** Nothing it did is stored. It can be run again from the start, which O2 guarantees gives the same thing."

**Proposed:** after "gives the same thing." add: "A body that needs a costly step which may not be taken (4.4) is dropped too: nothing it did is stored, and it can be run again from the start."

**Why.** A new cause of dropping that is not a cancellation. **Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** the added sentence goes.

### A7. 4.2 What the routine leaves out

**Now:** "The routine shows the plain case. Four things are left out of it and specified where noted: … and a lookup that meets the same computation already in progress waits for it (section 10)."

**Proposed:** "Four" becomes "Five"; the "and" before "a lookup" goes; before the full stop, append: "; and while a snapshot's inherited entries are confirmed, the routine goes no further than a cheap part for a node no demanded path waits on (4.4)".

**Why.** The routine says "Run the body". For such a node that is false. **Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

### A11. 7.1 Two words

**Now:** "A child whose declarer the new snapshot does not inherit, or whose declarer is deferred or passed over (4.4), is not confirmed without such a re-check, …"

**Proposed:** "deferred or passed over (4.4)" becomes "waiting for a demanded path or removed (4.4)".

**Why.** 4.4 as proposed no longer says "passes over", and never said "deferred". The rule of 7.1 is unchanged. **Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

### A12. 7.6 Budgets

**Now:** "**Budgets that are about this machine and this session** are given with each request: paths resolved, memory for the store, time. Exhausting one ends the request with an error, without stopping work that another live request is waiting on. They never enter a key and nothing is stored for them."

**Proposed:** append:

- **B1.** "A path resolved for a node no demanded path waits on (4.4) counts against no request's paths budget."
- **B2.** "If a demanded path later comes for the node, its path is resolved again, and that resolution counts against the budgets of the requests waiting for it."

**Why.** B1 is Leo's "Agreed." of 2026-12-15, measured: a request with a budget of 2 paths is answered while 4 paths are resolved for the snapshot (CL 2.3). B2 is measured for the version built first; without it a reader could take the node's path as free for good. B1 promises paths only: the time budget is not built (task #10575), and its ruled form is a stopwatch that runs while a request is owed an answer.

**Placement.** Task #10575 carries a paragraph for 7.6 on what a paths budget counts, in that task's own wording, which says that work done while confirming "is charged as any other, to the requests whose demanded answers it is done for". B1 must stand beside that sentence, or it is false for a cheap part. The PRD orders the two (section 9).

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** B2 changes: the path is not resolved again, and whether the request that comes is charged for it is not ruled.

### A13. 7.7 A ring of waits

**Now:** "A chain of waits that passes through a lookup, or through the re-check of an inherited entry (4.4), is not a cycle: that lookup misses and its body runs, and that entry is answered again by the routine of 4.2."

**Proposed:** add after it: "Where no demanded path waits on any node of such a chain (4.1), nothing on it is made to miss: every node of it waits for a demanded path (4.4), the node whose turn it was and its re-checks included, and no body starts for it." (Leo, 2026-12-15, question Q3: "The ring waits whole (Recommended)". Not taken: making only the lookup of the node whose turn it was miss.)

**Why.** "That lookup misses and its body runs" is false for a ring no demanded path waits on. As the scratch is built, what happens follows the order of path keys (PS section 6, item 2), so the sentence is not true of it yet. The first sentences of 7.7 stand: such a ring answers "cycle" once it is asked for (CL section 7, item 1).

**Carried by:** leaf γ. **Depends on:** Q3, ruled. **If Keep is chosen later:** needs a ruling of its own: the kept version drops, and does not keep, a lookup on such a ring.

### A14. Section 10, second bullet

**Now:** "- **Heavy synchronous work runs elsewhere and is waited for.** A section given to `cx.exclusive` runs on the thread of the resource it borrows: the kernel's own thread, a worker for an FEA or a solver library. The executor thread stays free."

**Proposed:** after "The executor thread stays free." add:

- **H1.** "A section is a costly step: while a snapshot's inherited entries are confirmed, it starts only for a node a demanded path waits on (4.4)."
- **H2.** "Work a kind does in its own body, outside a section, is part of its cheap part, and can run in full for a branch its reader is about to leave."

**Why.** H1 points to 4.4 and states the rule a second time nowhere. H2 is measured: a kind that computes in its own body runs in full inside a cheap part (CL section 1, item 2). It is written as a consequence, not as a duty on a kind's author. Asked whether it should be a duty (the PRD's question Q4), Leo ruled: "A consequence for now (Recommended)".

**Carried by:** leaf γ. **Depends on:** neither. **If Keep is chosen later:** unchanged.

### A15. Section 10, fourth bullet

**Now:** "- **Work for a snapshot nobody wants any more is dropped.** A slider that has moved on abandons the bodies waiting for the earlier tick. A body whose last waiter goes while it runs is dropped too. A call whose value nothing reads is dropped as it declares the last child a demanded path waits through, …"

**Proposed:** the third sentence becomes: "A body that no demanded path waits on any more (4.1) is dropped too, while it runs, whatever else still waits for it, unless it is the body of the node whose turn it is (4.4)." (Leo, 2026-12-15, question Q2: "Drop it at once (Recommended)".)

**Why.** As A6, S5. Task #11941 appends a known limit to this bullet; both stand.

**Carried by:** leaf γ. **Depends on:** Q2, ruled. **If Keep is chosen later:** a sentence is added on what a kept body holds and when it is let go.

### A18. Part E, the row "What changed"

**Now:** third cell: "Work outward from the change over the kept set, stopping where content is unchanged. Priority from the demand"

**Proposed:** "Work outward from the change over the kept set, stopping where content is unchanged; a costly step waits for a demanded path, and above a node that waits there is no stopping. Priority from the demand"

**Carried by:** leaf γ. Part E is not Part A, so it takes no row in the amendment log.

### A20. Part B, Example 7 (optional)

**Proposed:** after the bullet "Change `length`…", add:

"- Put a reader in front of it, `let shown = if detailed then peak else estimate`, demand only `shown`, and in one edit set `detailed` false and change `length`. `result` is evaluated as far as the call and stops there, because nothing demanded is waiting for it: the compute node's body does not start and no FEA runs. `shown` then takes the estimate and never reads `peak`, and `result` and `peak` leave the index. Had `detailed` stayed true, `shown` would have come for `peak`, `result` would have been evaluated again from the start, and the FEA would have run once."

**Why.** Example 7 is the contract's FEA, and 4.4's own picture is "an FEA behind an `if`". Measured on toy kinds (the design "Contract Example 7's shape"): N cheap parts, no costly run, at N = 100, 1,000 and 10,000, with the declared child decided by the first attempt's search and not by the test this plan keeps (PRD decision D4). The bullet's own source has not been run; the other examples are marked "(checked)", so this one would be marked "(not run)". **Carried by:** leaf γ. **If Keep is chosen later:** "evaluated again from the start" becomes "gone on from the call".

---

## Group 5. The record (Part C and the amendment log)

### A19. Part C

**Carried by:** leaf γ.

**"Ruled", one bullet** (wording not Leo's except the quotations):

"- **What the core does for a node no demanded path waits on, while it confirms what a snapshot inherited** (2.3, 2.4, 2.5, 4.1, 4.2, 4.4, 7.1, 7.6, 7.7, 10, G1, G4) was ruled from 2026-12-08 to 2026-12-15, on decision gate task 11499 and escalation esc-11515-4 (task #11515).
  - How deep the rule of 4.4 reached. The snapshot-function check found on 2026-12-08 that the core applied "The core never brings a node up to date on behalf of a reader whose earlier reads have changed" one read deep: a costly node two reads below a reader that left its branch was brought up to date for the branch just left. No answer was wrong. Put to Leo with three options, on the one worded "Every depth. A task changes the confirmation walk and measures whether the G1 work bound survives; nobody has measured that.", he answered: "This should apply."
  - A sentence approved and not landed. On 2026-12-09 Leo approved for 4.4, "LGTM" to its first part and "Use wording 1" to the rest: "This holds at every depth: a node is brought up to date only where a chain of readers leads from it up to a demanded path, and each reader on that chain is sure to make its read again, because nothing it read before that read has changed." It was to land only with a core that kept G1. It never entered this document. Under the rule below it holds for costly steps, and 4.4 says so in the wording he approved on 2026-12-15.
  - What was measured first, all as scratch code that was never merged. A search upward from each changed node kept the rule at every depth and broke G1. Leo's own ordering, to act only on a node known to be wanted, gave right answers and no costly run for a branch just left, and its index entries touched grew, where those of a walk that never waits do not, on 12 of 37 designs.
  - The rule. On 2026-12-15, on the four decisions of the design document for esc-11515-4: which rule, "One cheap look"; measure it before ruling on landing, "yes"; whether main's own growth beyond G1 is a defect, "Yes, it's a defect."; a cheap part run for a node no request waits on counts against no request's budget and has a counter of its own, "Agreed."
  - Landing. The same day, with the measurements: "Implement Drop first, with a milestone to decide whether to upgrade it to Keep." Drop: the work of a node that stops at a costly step is dropped, and starts again from the start if a demanded path comes. Keep: it is kept where it stood. That tests and standing checks count costly steps and not body starts: "yes". The counter he means: "cheap parts run that nobody came for".
  - Two costs he asked to have removed. Of a whole pass over demanded work at every wait and a scan of the waiting entries at every decision, neither seen by the counters: "these sounds like undesirable scaling to me and should be removed. establish, as soon as reasonably possible, whether they can be removed. if they can't be removed then that should come back to me for more design work at whatever point that becomes clear (PRD, Architect, etc)." Both were removed in scratch by keeping "a demanded path waits on this node" up to date as waits and demands change.
  - Choices ruled with the plan, on 2026-12-15, each a pick among options worded by the session that wrote it. A body that a request started and that no demanded path waits on any more, while other work nobody demanded still waits for it: "Drop it at once (Recommended)", and not "Let it run on" (4.1, 10). A ring of waits no demanded path waits on: "The ring waits whole (Recommended)", and not "The walk's node goes first" (7.7). What the counter of cheap parts that nobody came for counts: "Wide: all of them (Recommended)", bodies dropped before a costly step and bodies that ran to their end, and not "Narrow: only those cut short" (2.4). Whether heavy work in a section or a child node is a duty on a kind's author: "A consequence for now (Recommended)" (section 10).
  - What the version built first costs, as measured on the scratch: no section and no body of another node for a node no demanded path waited on, on every design and session run; index entries touched equal to a walk that never waits wherever nothing waits; above a costly value that waits, N readers cost about 2N where that walk stops at 3; a node that waited and is then wanted runs its cheap part twice. 4.4, G1 and G4 state these.
  - The plan: `docs/prds/evaluation-core-one-cheap-look.md`, which names the reports.
  - The wording of this entry, beyond the approved texts and the quoted rulings, is not Leo's."

**"Left to later designs", one item:**

"- **Whether a body that stops at a costly step is kept where it stood** (2.5, 4.4, G4; Leo, 2026-12-15: "Implement Drop first, with a milestone to decide whether to upgrade it to Keep."). Keeping it removes G4's second exception. Open with it: whether the request that comes for a kept node is charged for the path its cheap part resolved; what a kept body may hold, and for how long; a rule for rings. Decision gate: task 12119."

### The amendment log

One row per section of Part A changed, in the log's five columns (date, section, change, forced by, task), added by the leaf that carries the text: α for the words "sections started" and its sentence on body runs in 2.4; β for the words "bookkeeping steps" in 2.4; γ for the rest. Each row quotes the text before in full, as the log's head requires, and names the tests that hold the new text. On a conflict in the log every row is kept: tasks #10575, #11941 and #11516 add rows to it too.

---

## What rests on a piece that is argued and not built

| Text | What it rests on | What the PRD does about it |
|---|---|---|
| R1, H1, R7 | The promise was measured only while a snapshot's inherited entries are confirmed, and never in a core built to re-run claims. That a re-run starts only a section its first run took was read on main, not run. | Scenario 13 of the PRD holds it. |
| S3, just after a ring is broken | A lookup that ring-breaking made to miss on a ring a demanded path waited on must stay wanted while its body starts, or a three-lookup ring starts one body twice (traced by hand by a critic). How long it stays wanted is not settled. S3 as proposed has no case for it. | Leaf β settles it under test, with the three-lookup ring run under every order of its keys (scenario 18), and brings the missing clause of S3 to Leo. |
| R8's clause on a declared child, and A20 | How a declared child and its declarer are taken under the rule is not built: main's test of a declarer was never run together with the rule, and the scratch used the first attempt's search. | PRD decision D4: outcomes, designs and a stop rule in leaf γ. |
| R2's second sentence, R3's second sentence | Read from the scratch's code and from PS; no scenario of the scratch isolates them. | Scenarios 20 and 21 of the PRD. |
| S5, A15 and A13 as ruled | None is built. The scratch lets such a body run on, and for rings follows key order. | Each lands with its test in leaf γ (scenarios 14 and 15 of the PRD), not before. |
| The definitions of A3 | No landing counter exists. The wide reading has never been built. The scratch's figure for the narrow one is a difference of two counters that is inexact for bodies under a view. With two walks going at once the counts must still add up (scenario 22). | Leaf γ builds the counter to the meaning Leo chose (the wide reading) and checks it by reading it off each scenario. |
| 5.7, unchanged | What a dropped cheap part did with `previous` and `cx.keep` is seen by no one (read on main, not run). | Scenario 12; no text. |
