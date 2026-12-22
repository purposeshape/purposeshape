# Reify evaluation core: what the contract requires of a kind's author, and what each requirement is for

**What this is.** A record made on 2026-12-13 and 2026-12-14. It lists every sentence of Part A of `docs/evaluation-core-contract.md` that requires something of the author of a node kind, each marked with what it is for, with the check that exposes a breach and whether that check is built. Leo reviewed the marks on 2026-12-14 and accepted every one; section 1 has his verdicts. It is the owed work of ruling 2.4 of `docs/evaluation-core-contract.sort.md` (task #11413, escalation esc-11413-1). It is not part of the contract and changes none of its text.

**What it is for.** By ruling 2.4 every requirement on a kind's author stays contract and stays Leo's, and a builder may not add one. A builder who meets a wrong answer could otherwise add a requirement on kinds and so move a fault from the core to the kind. A sentence that requires something of a kind and is not a row here is new, and goes to Leo.

**What it does not do.**

- **It changes no ownership and no text.** The marks say what a requirement is for. Every row stays contract and Leo's, whatever its mark.
- **It is not kept in step with the contract.** It was taken at main `b7c3f0a143` and brought up to main `e35b6afa25`; line numbers are of the contract at that commit. Before relying on a row, diff the contract from that commit.
- **Its marks were made by reading.** No test was run to make them. Where a mark rests on a trace that was not finished, the row says so. The check facts (which test exists) were read from the two crates at main `b7c3f0a143`, and corrected by one reader for what landed up to `e35b6afa25`.
- **Rows R77 and R79** were added in that second pass and were read by the session's lead only.

**Words.**

- **The core**: the new evaluation engine, crate `reify-eval-core`. **The contract**: `docs/evaluation-core-contract.md`; Part A is its rules.
- **A kind**: a sort of computation a node can be (a value cell, a constraint, a solve, a shape). Its **author** writes its **body**, the code that runs, and the function that gives a result its **content**, a hash that stands for the result.
- **The ten**: the obligations O1 to O10 of section 2.2, which the contract says "are the whole of what makes a kind safe to add" (line 104). Since 2026-12-13 there is an eleventh, O11.
- **A view**: the core's what-if. A body supposes outcomes at some places and reads the rest of the design in that state. A **solve** is a kind that tries candidate values through views; each try is a **trial**.
- **G0**: the contract's statement (line 526) that an answer depends on the snapshot and on nothing else, except through a result that is not deterministic.
- **The instance crate**: `reify-eval-instances`, where the kinds of the real language are being built. The kinds inside the core crate are toy kinds for its tests.

**How it was made.** Four readers took Part A section by section and listed every clause that binds whoever writes a kind (201 raw entries). A fifth looked only for requirements the text relies on and never states. A sixth read the two crates to find which checks exist today. I merged those into one list. Two seats then wrote, for each row, the mark, what it is for, a breach and the check. A critic read the whole against the contract and the code; it disputed four contested marks and found about fifteen faults in rows, four missing requirements and three sentences wrongly left out. Those corrections are applied here, and the detail file says for each row what the critic changed.

## 2. How to read the tables

**Mark: what the requirement is for.** Task #11413 named four marks. The team needed four more to sort every row without forcing; Leo accepted the four added marks (section 1).

| Mark | Meaning |
|---|---|
| **a** answer | The definition of the answer itself needs it. |
| **b** store | Only an engine that stores and shares results needs it. |
| **c** cannot break silently | A breach cannot be written (the interface or the compiler stops it), or gives a named failure, and never a wrong answer. Each row says which: *cannot be written*; *ruled refusal* (the two of ruling 2.3 of the sort record); *error in the design* (the three that ruling 2.3 says stay meaning). |
| **d** resources | It is about resources or stopping. No answer is at stake. |
| **cost** (added) | A breach loses only reuse or sharing: more work, never another answer. |
| **promise** (added) | It is the premise of a promise of the core other than a right answer. The row names the promise. |
| **layer** (added) | It is the meaning of the language or of the solve design, which a kind carries out. The core gives the same answer on every core in any order whether or not the kind keeps it; the answer is wrong against the language, not against the snapshot. |
| **none** (added) | On reading, it asks nothing of an author. |

**The test for a against b.** Take a plain interpreter that evaluates one snapshot from scratch, stores nothing between evaluations, shares nothing between places, runs each body once and hands its one result to every reader of that place. If a kind that breaks the requirement can make that interpreter's answer wrong, or dependent on something other than the snapshot (the order things are asked for, the time, another kind's side effect), the mark is a. If the interpreter stays right and the breach shows only when results are stored and found again, shared between identical instances, inherited after an edit, handed to another core, or when a body is dropped and run again, the mark is b.

**One rule behind every mark:** a row is marked on the assumption that every other requirement is kept. Where a row gives a wrong answer only together with a breach of another row, it says so.

**"Not a separate requirement"** means the row is a special case or a restatement of another row, named beside it. It stays in the list because the sentence is in the contract.

**Stated**: *obligation* (one of the ten, or written with "must" or "a requirement"); *fact* (written as a fact about bodies or results, which is true only if the author makes it true); *comment* (in a comment of a code block); *implied*; *nowhere*.

**Check built / reaches real kinds.** First word: does a check that exposes a breach exist in the code today (yes, partly, no). Second word: does a kind written outside the core crate get that check without its author doing anything (yes, partly, no). A test over the core crate's toy kinds proves the core, not a kind someone writes later.

## 3. What the list shows

**1. The count.** 99 rows. 22 are the obligations O1 to O11 cut by clause. 69 are stated outside them. 8 are relied on and stated nowhere. Of the 99, 40 are written as obligations, 47 as facts, 2 in comments, 2 are implied, 8 are nowhere. The earlier list had 68 units; 60 of them are in a row here and 8 are left out, each with its reason (last section): 5 describe the interface and 3 are designs that section 7.3 permits and does not require.

**2. The ten are not the whole.** Line 104 says they "are the whole of what makes a kind safe to add". Twenty rows outside the ten change an answer (mark a or b) and are not special cases of one of the ten:

- binding every kind: the version is raised when the body's meaning changes (R19); a kind's ID is its own (R21); a failure is returned as a result only when it follows from the inputs (R23); diagnostics are part of the result (R25); a result does not show how it was reached (R26); a read through a `Held` happens inside the section that uses it (R56);
- binding some kinds: outside engine versions enter the key (R20); a part of a shape is not named by a definition name (R29b); the rules for a result that is not deterministic (R37, R38, R39, R41a, R42a); the children a result declares are covered by its content (R50); values answered for a loop between solves are the only set that fits (R49, where who is bound is not settled);
- stated nowhere: U1, U2, U3, U5 and U8 in chunk I.

Three more are premises of another promise of the core (R46, R47, R52). The chief one is R46: a solve supposes only the places that take its answer. A kind that keeps all ten and breaks R46 gets trials that are not the truth about the supposed design, with no failure and no report.

**3. What was wrong in the earlier marking, and where this list differs from it.**

- O6 (a body does not change what it read) is marked **a**, not b. The review of 2026-12-07 called O6 "the one visible only because results are shared". Both the marking seat and the critic find that it needs no store: one result per place goes to every reader of that place, so a reader that changes it makes another reader's answer depend on which ran first. The contract's own check for O6 is that test, on a fresh core.
- O2's "in the same order" (R03b) and O3's "no path" (R05) are marked **cost**, not b, each at medium confidence: alone, each loses reuse and not an answer.
- O8 (the determinism claim) and the kernel half of O3 are **a**, as that review said.

**4. Checks.** Of the 31 rows marked a, b or promise that are not special cases, 12 have no check at all. For only 4 (R03a, R12, R13, R16) is there a full check that also reaches kinds outside the core crate, and it reaches them only in part. Three facts sit behind many rows:

- The debug mode's re-run of a sample of bodies that claimed determinism is built (`Builder::rerun_claims`). The instance crate turns it on in one unit test only, not over its corpus, while every kind there claims determinism. Since task #10665 (landed after the list was first taken) that crate's corpus runner does build every core in the core's debug mode, which re-derives every answer, and keeps what the core reports instead of discarding it.
- The two-places test and the order check live in the core crate's test binary over toy kinds and are not exported. The instance crate wrote its own versions over its corpus. Line 319, "Every kind gets this test", is unmet for a kind added anywhere else.
- The build plan (`docs/prds/evaluation-core.md`, section 14) and `docs/legibility/design-invariants.md` say O1, O6 and O7 are "convention only". That is stale: the order check catches toy kinds built to break O1 and O6, and the instance crate has content tests for O7.

**5. What binds no real kind today.** `cx.previous`, `cx.keep` and `cx.changed` were built on 2026-12-13 (task #10572); no kind in the instance crate uses them, so the rows about what was there last time (R04, R36 to R40, R42a) bind only the core crate's toy warm kind. `cx.emit` and `cx.progress` are not built, so R35 has no subject in code. No kind in the instance crate returns a result claimed not deterministic, and none uses a kernel yet.

**6. Where the contract's text and the build differ** (found in passing; none is changed here):

- R20: the text says the version of each outside engine a kind calls is in the recipe. The built recipe is the kind's ID and version only, and the kind interface has no member for an engine version.
- R46: the requirement sentence says "a solve" and "places that take its answer"; the sentences around it say "a view" and "places that read its opener".
- Line 176 says a missing cell reads "the same as a real `undef`"; the built adapter gives a stand-in of its own that every operation passes on (R71a, R72, U6).
- Line 133 says a section's handle has `emit`; the built one has `cancelled`, `progress` and `hold`.
- Line 522 says the evaluator's rounds have "its own counter"; none was found (R71b).
- R34: line 491 says an expression cannot catch a graph failure; the built adapter turns one failure, a member whose presence is undetermined, into a value for a reader.
- Line 467 says the three planning rules "are what lets the core give answers that do not depend on order". Two seats could not build a case that shows it (R64).

**7. Ruled, and not in the text yet.** On 2026-12-14 (esc-10573-3) Leo ruled that every kind must say the estimated size of its result in bytes, with no default (`Kind::size`), in task #10573's merge. That is one more requirement on every kind's author, about resources (mark d). It is not a row here because the contract does not hold it yet; it joins the list when #10573 lands.

## 1. Leo's verdicts (2026-12-14)

The questions and the option texts are the session's wording; what Leo picked is quoted. The session was `team-reify-11413-290650`, held by dialog.


**The added marks.** Asked: "Your task #11413 named four marks ... The team added four more to sort all 97 rows: 'cost' (a breach loses only reuse), 'promise' (the premise of a promise of the core other than a right answer, such as a trial being the truth about the supposed design), 'layer' (the language's or the solve design's meaning, which a kind carries out; the core answers the same on every core either way) and 'none' (asks nothing of an author). Do the four added marks stand?"
Leo picked: "All four stand (Recommended)". The option's text: "The list is recorded with eight marks. 24 rows read 'layer', 9 'cost', 3 'promise', 6 'none'. Nothing changes ownership: every row stays contract and yours. A reader can see at a glance which requirements the core itself needs (a, b, promise) and which are another design's meaning."

**Chunk A, the ten obligations cut into 21 rows (R01a to R18).** Asked whether he accepts the marks, three of which differ from what the review of 2026-12-07 suggested: O6 marked a; O2's "in the same order" and O3's "no path in a result" marked cost, each at medium confidence.
Leo picked: "Accept all 21 (Recommended)". The option's text: "The marks are recorded as shown, with the two medium-confidence ones (R03b, R05) recorded as medium and the reason given. No text changes. O6 moving to 'a' means the earlier caution is recorded as corrected."
Not covered by that verdict: R77 (O11), added to chunk A afterwards when the list was brought up to main `e35b6afa25`.

**R77 (O11) and R79.** Asked whether the mark 'resources' stands for both rows, which no team seat reviewed.
Leo picked: "Both stand (Recommended)". The option's text: "R77 and R79 are recorded as 'resources or stopping; no answer at stake', with the note that only the lead read them. Chunk A is then 22 rows, all accepted."

**Chunk B, 21 rows outside the obligations that bind every kind or one family (R19 to R35, R75).** Asked whether he accepts the marks; the question named the seven rows marked as changing an answer (R19, R20, R21, R23, R25, R26, R29b).
Leo picked: "Accept all 21 (Recommended)". The option's text: "The marks are recorded as shown. No text changes. The seven answer-changing rows go onto the follow-up list I bring you at the end, where you choose which join the obligations and which get a check."
Caveat: the message carrying chunk B's tables failed to send (too long) before the dialog opened, so he answered from the question's own text and the linked working copy of this list. The tables were sent afterwards and he was asked to confirm.

**Chunk B, confirmed after the tables reached him.** Asked: "Having seen them, does your acceptance of chunk B stand?" Leo picked: "It stands".

**Chunk C, 11 rows on results that are not deterministic and on what was there last time (R36 to R44).** Leo picked: "Accept all 11 (Recommended)". The option's text: "Recorded as shown. The two gaps (no kind can state its tolerance; R43 binds nobody as built and uses 'deterministic' more loosely than the contract) go onto the follow-up list for the end."

**Chunk D, 6 rows on kinds that open a view (R45a to R49).** Leo picked: "Accept all 6 (Recommended)". The option's text: "Recorded as shown. R46's two wordings (a solve or any view; takes its answer or reads its opener) and its absence from the obligations go onto the follow-up list for the end." R46 and R47 stay marked 'promise', not 'answer'.

**Chunks E and F, 10 rows on kinds that declare children or control structure and on kinds that use a kernel (R50 to R58, R78).** Leo picked: "Accept all 10 (Recommended)". The option's text: "Recorded as shown. R50 (covered by content) and R56 (read through the wrapper) go onto the follow-up list as candidates to state inside obligations O7 and O10."

**Chunks G and H, 20 rows from section 8 and on the expression evaluator's adapter (R59 to R74, R76).** Leo picked: "Accept all 20 (Recommended)". The option's text: "Recorded as shown, with R64, R65 and R66 recorded at medium confidence and the reason. Whether the contract's sentence crediting them with order-independence should be tested or reworded goes onto the follow-up list."

**Chunk I, the 8 requirements relied on and stated nowhere (U1 to U8).** Asked whether he accepts that these eight are requirements on a kind's author, with the marks shown. Leo picked: "Accept all 8 (Recommended)". The option's text: "They are recorded in the list as requirements the contract relies on, with their marks. No text changes. You choose which get a sentence in the contract in the follow-up question."

**Result: every one of the 99 rows is accepted with the mark shown in section 4. No mark was corrected.**

**Where the list is recorded.** Asked how the accepted list should be recorded beside the sort. Leo picked: "One file with the detail (Recommended)". The option's text: "I land docs/evaluation-core-contract.requirements.md now: your verdicts in your words, the summary, the 99-row tables, and the per-row detail (reason for the mark, a breach, the check and its evidence). About 260 KB, the size of the sort record. Docs only, no contract text changes. A future builder can check a new sentence against it."

**Follow-ups.** Two questions put in the same dialog (which follow-ups on the contract's text to file, items 1 to 4; which on checks, items 5 to 8) came back with no answer. Nothing was filed on them.

**Follow-ups on the contract's text.** Asked which to file (1: one decision task that drafts sentences for the answer-changing requirements outside the obligations and what 'the whole of what makes a kind safe to add' should then say; 2: one decision task on the two wordings of 'a solve supposes only the places that take its answer' and whether it joins the obligations; 3: one decision task on who carries an outside engine's version, the core or the kind; 4: five text-versus-build differences appended to existing task #11415). Leo picked: "All four (Recommended)".

**Follow-ups on checks.** Asked which to file (5: export the two-places test and the order check from the core crate; 6: a test with a toy planning kind that reads a value; 7: a test of the two medium-confidence 'cost' marks; 8: a design-first task for catching a changed kind body with an unchanged version). Leo picked: "5, 6 and 7; 8 later (Recommended)". The check for the version rule (row R19) is therefore open: nothing catches a kind whose body changed under an unchanged version, and no task is filed for it.


## 4. The rows


### Chunk A. The ten obligations of section 2.2, clause by clause (22 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R01a | 106 | “No global, no thread-local, no clock, no file, no environment variable, no engine-level table” | every kind | obligation | **a** answer; also b | partly / partly |
| R01b | 106 | “nothing about its own declaration except through reads” | every kind | obligation | **c** cannot break silently (cannot be written); also b | yes / yes |
| R02 | 107 | O2, first clause. A body makes one request at a time. | every kind | obligation | **c** cannot break silently (ruled refusal) | yes / yes |
| R03a | 107 | “it makes the same requests” | every kind | obligation | **a** answer; also b | yes / partly |
| R03b | 107 | “in the same order” | every kind | obligation | **cost** | yes / partly |
| R04 | 107 | O2, third clause. What a body was given from last time may change what it asks through a view, never its other requests. | a kind that uses previous | obligation | **b** store | partly / no |
| R05 | 108 | O3, first half. A result contains no path. | every kind | obligation | **cost**; also b | yes / partly |
| R06 | 108 | O3, second half. A result contains no address inside a live kernel. | every kind; in practice a kind that uses a resource | obligation | **a** answer; also b | yes / no |
| R07a | 109 | “It holds nothing shared while it waits.” | every kind; in practice a kind that uses a resource | obligation | **d** resources | partly / partly |
| R07b | 109 | “that the closure does not wait, that nothing borrowed from the kernel leaves it, that it does not take the body's handle with it, and that a body holds across a wait nothing that cannot move between threads, such as a standard lock guard” | every kind; in practice a kind that uses a resource | obligation | **c** cannot break silently (cannot be written); also d | yes / yes |
| R08 | 109 | O4, first thing the compiler cannot check. A resource type does not hand out shared ownership of itself. | the author of a resource type | obligation | **d** resources | no / no |
| R09 | 109 | O4, second thing the compiler cannot check. A section does not block on anything that a body or the host would have to supply. | a kind that uses a resource | obligation | **d** resources | no / no |
| R10 | 110 | O5, first clause. A body stops: it bounds its own work. | every kind | obligation | **d** resources | no / no |
| R11 | 110 | O5, second clause. Running out of its own bound is an outcome like any other (returned as an ordinary outcome and stored). | every kind | obligation | **none** | no / no |
| R12 | 111 | O6, first clause. A body does not change what it read. | every kind | obligation | **a** answer; also b | yes / partly |
| R13 | 111 | O6, second clause. A result is immutable once returned, including through a kernel. | every kind; in practice a kind that uses a resource | obligation | **a** answer; also b | yes / partly |
| R14 | 112 | O7, first clause. content covers everything a reader can see of the result. | every kind | obligation | **b** store | partly / partly |
| R15 | 112 | O7, second clause. A part of a result that should not disturb its readers when it changes is a separate node (it may not simply be left out of content). | every kind | obligation | **cost**. Not a separate requirement (see R14) | no / no |
| R16 | 113 | O8. A body says truthfully whether its result is deterministic. | every kind | obligation | **a** answer; also b | yes / partly |
| R17 | 114 | O9. A body that opens a view makes every other read first. | a kind that opens a view | obligation | **c** cannot break silently (ruled refusal) | yes / yes |
| R18 | 115 | O10. What a body makes inside a resource and keeps, it wraps with hold, so that it is released when nothing holds it. | a kind that uses a resource | obligation | **d** resources | partly / no |
| R77 | 116 | O11 (added 2026-12-13). A resource keeps no held thing: not in its state, in state it shares, in a thread-local, or by what a release leaves in it. | the author of a resource type | obligation | **d** resources | partly / no |

### Chunk B. Every kind: requirements outside the ten (21 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R19 | 85 | The author raises the kind's VERSION when the body's meaning changes. | every kind | comment | **b** store | no / no |
| R20 | 71, 308 | The version of each outside engine a kind calls enters its recipe and so every key. | a kind that calls an outside engine | fact | **b** store | no / no |
| R21 | 84 | A kind's ID is its own: no other kind has it. | every kind | implied | **b** store; also c | partly / partly |
| R22 | 92, 295, 296 | content returns the hash of the value where hashing is cheap, and None only where the result is not sensibly hashable. | every kind | comment | **cost**. Not a separate requirement | no / no |
| R23 | 496, 496 | A body returns a failure as an outcome only when it follows from the inputs. A failure that does not (out of memory, a passing kernel fault) is returned in place of an outcome and is never stored. | every kind | fact | **a** answer; also b | partly / partly |
| R24 | 494 | A body that reads a failed input normally returns "blocked by the failure at this ref". | every kind | fact | **layer**. Not a separate requirement | partly / partly |
| R25 | 506 | Diagnostics are part of a result (not a side channel). | every kind | fact | **b** store | no / no |
| R26 | 354, 315 | A result does not show how it was reached: no iteration count, no "was warm started". | every kind | fact | **b** store; also cost | no / no |
| R27a | 318 | “They name what they are about by ref” | a kind that produces verdicts or diagnostics | obligation | **cost**; also b. Not a separate requirement (see R05) | yes / partly |
| R27b | 318 | “a position in source by its place in the declaration's tree, not by a byte offset” | a kind that produces verdicts or diagnostics | obligation | **a** answer; also b. Not a separate requirement (see R01) | no / no |
| R28 | 316 | A shape is in its instance's own frame; the parent places it. | a geometry kind | obligation | **cost** | no / no |
| R29a | 317 | “Never by a path” | a geometry kind | obligation | **cost**; also b. Not a separate requirement (see R05) | no / no |
| R29b | 317 | “a definition name” | a geometry kind | obligation | **b** store; also cost | no / no |
| R29c | 317 | “a number a kernel handed out” | a geometry kind | obligation | **a** answer; also b. Not a separate requirement (see R06) | no / no |
| R30 | 315, 315 | A structure value is its type's qualified name and type arguments, the value of every present parameter, and every value decided at or below its instance by relative path; it holds nothing derived. | the structure value kind | obligation | **layer**; also b, cost | no / no |
| R31 | 71, 72, 74, 149 | A declaration a kind builds holds no path, no definition name and no source text in its recipe, binds no input to a path, and a ref never goes up or is absolute. | a kind that declares children | fact | **c** cannot break silently (cannot be written); also b | yes / yes |
| R32 | 324 | The kept-code list of section 5.4 (eight bullets): things kept code does that break "a result must not contain where it is", each "work for a node-kind design, not for the core". | every kind | fact | **none** | partly / partly |
| R33 | 511 | Heavy synchronous work runs in a section on a resource's thread and is waited for, not on the executor thread. | every kind | fact | **d** resources. Not a separate requirement | no / no |
| R34 | 494 | A graph failure is not a language value and an expression cannot catch it. | a kind that evaluates expressions | fact | **layer** | partly / partly |
| R35 | 506, 501 | Progress goes only through cx.progress and nothing an answer depends on rides on it; a partial result is published only while the body is still working. | a kind that reports progress or publishes partial results | fact | **none** | no / no |
| R75 | 151 | A read names the type it expects, and that is the type the kind at the place read gives. | the author of a reading kind (with the author of the kind it reads) | fact | **c** cannot break silently (error in the design (ruling 2.3)) | yes / yes |

### Chunk C. Kinds whose results are not deterministic or that use what was there last time (11 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R36 | 363, 347 | A body that used previous returns a result that is not deterministic. | a kind that uses previous | fact | **none** | no / no |
| R37 | 353 | What a body was given from last time may change which acceptable result it returns, never its class. | a kind that uses previous | obligation | **a** answer | partly / no |
| R38 | 353 | Whether a solve succeeded, and whether a strict unknown was judged uniquely determined, is computed from points derived from what the body read before opening any view. | a solve kind | obligation | **a** answer | no / no |
| R39 | 364 | A body gives an acceptable result with or without what it was given from last time. | a kind that uses previous | obligation | **a** answer | partly / no |
| R40 | 355 | A body may return the last final result at its path only when the new one is within its tolerance, measured against a result computed cold from what this run read. | a kind that uses previous | fact | **a** answer. Not a separate requirement (see R41) | partly / no |
| R41a | 529 | “Separately, each such result is within its kind's tolerance of one computed cold.” | a kind whose results are not deterministic | fact | **a** answer | no / no |
| R41b | 349 | “any result the body returns for a key is acceptable for that key” | a kind whose results are not deterministic | fact | **none** | no / no |
| R42a | 362 | “It is immutable” | a kind that uses keep | fact | **b** store | no / no |
| R42b | 362 | “is not part of the result's content” | a kind that uses keep | fact | **none** | no / no |
| R43 | 352 | A solve may claim to be deterministic only if its outcome is deterministic given that its non-deterministic inputs conform to their declared tolerances (Leo's words, 2026-12-09). | a solve kind | obligation | **a** answer. Not a separate requirement (see R16) | partly / yes |
| R44 | 459 | There is no "keep the previous value" as state: an unknown a solve does not decide is not answered with its old value. | a solve kind and the kind of a solved thing | fact | **a** answer. Not a separate requirement (see R37) | partly / partly |

### Chunk D. Kinds that open a view (6 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R45a | 373 | “So anything a view may substitute must have exactly one path.” | a kind that opens a view; the kinds that make supposable places | obligation | **c** cannot break silently (error in the design (ruling 2.3)) | yes / yes |
| R45b | 373 | “Every sub, every element of a collection, and every node a body declares has one. A structure value that has flowed from where it was made has none” | a kind that opens a view; the kinds that make supposable places | fact | **layer** | no / no |
| R46 | 383, 383 | A solve supposes only the places that take its answer (older wording, still present nearby: a view supposes only places that read its opener). A what-if on any other place is asked of an edited snapshot, not of a view. | a solve kind by the requirement sentence; every kind that opens a view by the sentences around it | obligation | **promise**: a trial is the truth about the supposed design | no / no |
| R47 | 457 | Each solved thing is a node that reads the solve and takes its part. | the kind of a solved thing (instance kinds) | fact | **promise**: a trial is the truth about the supposed design | partly / no |
| R48 | 374 | A solve substitutes outcomes with exactly the content its result will give. | a solve kind | implied | **cost**: a trial is the truth about the supposed design (the value half); also promise | partly / no |
| R49 | 383 | Where a loop between view-openers is answered with values and not "cycle", they are the only set that fits. | unclear: the core, or a solve kind that solves loops | fact | **a** answer | no / no |

### Chunk E. Kinds that declare children or control structure (7 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R50 | 391 | The children a result declares are part of the result, so its content covers them: two identical instances declare the same children. | a kind whose result declares children | fact | **b** store | partly / partly |
| R51 | 392 | Within one run a body does not declare one step with two different declarations. | a kind whose body declares children | fact | **c** cannot break silently (error in the design (ruling 2.3)) | yes / yes |
| R52 | 392 | The step a body chooses for a child is the chain of call sites and iteration indices, not the argument values; inside an iteration the child keeps its path only while the order holds. | a kind whose body declares children | fact | **promise**: a place keeps its path across re-elaboration (7.5): demand, selection and what was there last time survive; also cost | partly / no |
| R53 | 420 | Each element of a collection has exactly one step; the other form of address is a lookup. | the collection kind | fact | **layer**. Not a separate requirement (see R45) | no / no |
| R54 | 430, 430 | Where a kind makes its own work limit configurable, the body reads the setting, so it is in the key. | a kind with a configurable work limit | fact | **a** answer. Not a separate requirement (see R01) | partly / partly |
| R55 | 186 | A declaring scope binds an argument without reading it. | the scope or instance kind | fact | **layer**; also cost | no / no |
| R78 | 406 | A guarded member answers "absent" under a false guard, and under an undefined guard the failure "presence undetermined" (counted with undetermined verdicts, not as an error). | the instance kinds | fact | **layer** | partly / partly |

### Chunk F. Kinds that use a resource (a kernel, a solver library) and the authors of resource types (4 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R56 | 335 | A kind reads a held thing through its Held inside the section that uses it (never copies a value out of a Held before the section starts). | a kind that uses a resource | obligation | **b** store | partly / partly |
| R57 | 341 | Each kernel can free one shape (a precondition of the geometry kinds). OCCT can; the other kernels cannot yet. | the author of a resource type | fact | **d** resources | partly / no |
| R58 | 178, 178 | A solver library that calls back synchronously runs on a thread of its own, outside any pool a body can wait for, with a bridge turning each callback into a request; a library that holds a process-wide lock across its callbacks cannot be hosted. | a solve kind using a callback library | fact | **d** resources. Not a separate requirement (see R09) | no / no |
| R79 | 337 | Neither a release of a held thing nor the dropping of a resource may be the only thing that undoes an effect outside the process. | a kind that uses a resource, and the author of a resource type | fact | **d** resources | no / no |

### Chunk G. The solve kind, the planning kinds and the instance kinds (section 8) (15 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R59 | 449, 449, 451 | One solve per coupled group, living at the lowest scope that contains all its unknowns and constraints, and named by its first unknown. | the planning kinds | fact | **layer**; also cost | partly / partly |
| R60 | 455 | A solve reads its problem as data: which unknowns it owns, and the source of the constraints and objective. | a solve kind | fact | **layer**; also a. Not a separate requirement (see R01) | partly / partly |
| R61a | 456 | “It **evaluates trials through a view**, substituting every unknown it owns.” | a solve kind | fact | **layer** | partly / partly |
| R61b | 456 | “Before that it reads declarations, source, and what it is given from outside its instance: the arguments, and the names of the writer of its braces, that its constraints can read.” | a solve kind | fact | **layer**; also cost | partly / partly |
| R61c | 456 | “Everything else it reads through the view.” | a solve kind | fact | **c** cannot break silently (ruled refusal). Not a separate requirement (see R17) | yes / yes |
| R62 | 456 | A solver that assigns unknowns one at a time gives the unassigned ones an outcome that says so. | a solve kind | fact | **layer** | partly / no |
| R63 | 457, 459, 459 | A solve's result gives each unknown it owns a decision: its value, or the reason it has none. Deciding nothing for an unknown is a value (undefined, with the reason), not a failure, and does not take the other unknowns with it. | a solve kind | fact | **layer** | partly / partly |
| R64 | 472, 472 | Planning reads declarations only, never values. Structure under a guard or a count is reported as "present if". Which constraints count for an unknown is decided from the source, before anything runs. | the planning kinds | obligation | **layer**; also cost | partly / partly |
| R65 | 473, 473 | A scope's own result does not read its planning nodes; they, and the node that declares one solve per group, are fixed children of the scope. | the scope kind | obligation | **layer**; also cost | no / no |
| R66 | 474, 474 | Unknowns of different owners are never one group; each instance decides its own unknowns from what it is given. | the planning kinds | obligation | **layer** | partly / partly |
| R67 | 472 | A solve handed a group larger than the values require leaves out what is absent and answers each part that is then independent on its own. | a solve kind | fact | **layer** | partly / partly |
| R68 | 467 | An applied purpose's constraints are verdicts against the result and are never part of a solve's problem. | the planning kinds and a solve kind | fact | **layer** | partly / partly |
| R69 | 464 | A constraint outside the instance that decides an unknown is checked against the result, and its verdict names the unknown it could not reach. | the constraint kind | fact | **layer** | no / no |
| R70 | 476, 476, 476, 478 | Where the solve design stands (line 473 and 475): a constraint whose guard reads an unknown is present or absent in each trial; no limit on a group's size and never a simplified problem; an unknown inside structure another unknown of the group controls, and a problem mixing pose and real unknowns, answer "not built yet". | a solve kind | fact | **layer** | no / no |
| R76 | 463, 464, 466 | Who decides an unknown: each written `auto` is one decision made where it is written; written in a definition it is decided inside each instance by the constraints inside that instance that the source lets it affect; an instance that an argument's expression makes belongs to the writer; `let` and `sub` behave the same way. | the planning kinds and the instance kinds | fact | **layer** | partly / partly |

### Chunk H. The expression evaluator's adapter (5 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| R71a | 177 | “Its adapter runs it against the answers it has, notes what was missing, waits for those, and runs it again.” | the expression evaluator's adapter | fact | **layer** | partly / no |
| R71b | 525 | “The exception is the expression evaluator, which its adapter runs once per round of refs that could only be computed from earlier answers.” | the expression evaluator's adapter | fact | **cost** | no / no |
| R72 | 177 | A pass that met a missing answer declares no child, so nothing is ever made from a stand-in value. | the expression evaluator's adapter | fact | **layer** | partly / no |
| R73 | 177 | The evaluator must first read through one interface. | the expression evaluator | obligation | **a** answer. Not a separate requirement (see R01) | partly / partly |
| R74 | 347 | Expressions are deterministic. | the expression evaluator | fact | **a** answer. Not a separate requirement (see R16) | partly / partly |

### Chunk I. Relied on by Part A but stated nowhere as a requirement (found by the hunter seat) (8 rows)

| Row | Line | What is required | Of whom | Stated | Mark | Check built / reaches real kinds |
|---|---|---|---|---|---|---|
| U1 | 515 | A section, or the resource type it runs on, must leave nothing in the resource that changes what a later section computes: no unreset global options or tolerances, no leftover model entities. Only things it makes and wraps with hold may stay. | every kind that uses cx.exclusive, and the author of each resource type (kernel, gmsh, solver library) | nowhere | **a** answer; also b | partly / no |
| U2 | 112 | Where a kind hands the core a value with a hash it computes itself, the hash must cover everything a reader can see of that value. This covers a constant bound in a declaration (Input::of in Binding::Constant, via cx.child or declares), an outcome it supposes in a view (Substitution of Input::of), and a failure description (Description::of). The supposed outcome must also be of the type the supposed place's readers expect. | any kind that declares children with constants; every view-opening kind (solves included); any kind that returns Failure::Described | nowhere | **b** store | no / no |
| U3 | 106 | A kind's content(out), declares(out, step) and steps(out) must depend on their arguments alone, never on globals, interners, caches, addresses or randomly seeded hashers, and must give the same result in every process and build. | every kind author (these functions are not the body, so O1 does not bind them) | nowhere | **a** answer; also b | partly / partly |
| U4 | 335 | A section must turn every kernel error into a returned value rather than panic. A resource type's Release::release must neither panic nor wait. content/declares/steps must not panic. | kinds using cx.exclusive; authors of resource types (Release impls); every kind for content/declares/steps | nowhere | **d** resources | no / no |
| U5 | 97 | A kind's steps(out) must yield every step for which declares(out, step) gives a declaration, no other step, and none twice. | kinds whose values declare children (scopes, collections, instances) | nowhere | **a** answer | partly / partly |
| U6 | 177 | The expression evaluator's adapter must not request a ref that a pass reached only because a missing answer read as undef. A branch or function that took the undef path must not leave a recorded read the design does not make. | the expression evaluator's adapter | nowhere | **layer**; also cost | partly / partly |
| U7 | 115 | A section must release, before it returns, every thing it made inside the resource that it does not wrap with hold and keep. | kinds using cx.exclusive on resources needing explicit release (gmsh model entities, solver workspaces) | nowhere | **d** resources | no / no |
| U8 | 515 | A body has no effect other than its result, the children it declares and what it wraps in a resource: no log, file, global sink or message that another party relies on. | every kind | nowhere | **b** store | no / no |

### Two sentences that require a check, not a behaviour

- Line 320: “Every kind gets this test.” Every kind is put through the two-places test (the check for R05 and R06). It is the one sentence of Part A that makes a check mandatory for each kind. It is unmet for kinds outside the core crate: the harness lives in the core crate's test binary and is not exported; the instance crate wrote its own version over host answers, and a kind added elsewhere gets nothing.
- Line 353: “It is tested per kind, by solving cold and warm.” Every solve kind is tested cold and warm (the check for R37 and R38). The core crate has cold-and-warm tests for its toy warm kind since 2026-12-13; no real solve kind exists to test.

### Sentences read as binding nobody who writes a kind

Each was extracted by a reader and left out, with the reason.

- Line 46: “Every computed thing is the result of a node”: statement of the model.
- Line 151: “A body cannot behave differently because an input is still being refined.”: held by the interface: a read carries no freshness.
- Line 195: “Substituting a value at a path exists only inside a solver's view”: a fact about the core API.
- Line 254: “Its result is found and its body does not run.”: consequence of O1, O2, O7, O8.
- Line 256: “Two bolts with the same argument contents follow the same chain.”: consequence of O1, O3.
- Line 280: “A debug mode re-derives every answer by following its chain and compares. The two must agree.”: a check on the core.
- Line 287: “A stored result applies to a node if, reading the same things in the same order, the node finds the same contents now.”: the storage rule itself; binds the core.
- Line 299: “a reader that looks inside it is making a recorded read of it”: how the core records reads.
- Line 447: “The solve is a node. The core has nothing for it that other nodes do not use.”: framing sentence.
- Line 456: “What it is given that depends on its own answer is a cycle, and is reported.”: the core's cycle rule.
- Line 457: “Its readers depend on the solve and are evaluated once.”: consequence of R47 and the lookup.
- Line 470: “**How groups are formed** is the job of ordinary nodes: what unknowns exist below a scope, which constraints bear on which, which groups live here. Three rules bind them.”: introduces the three rules R64 to R66.
- Line 474: “A missed coupling that an evaluation meets is never answered wrongly: it is resolved to the only set that fits, or reported.”: a promise of the core's loop handling.
- Line 525: “A body that makes n reads runs once.”: a promise of the core's executor.
- Line 513: “A long section already running is told through `cancelled`.”: the text does not require a section to poll cancelled; only latency depends on it.
- Line 406: “a guarded member reads its own guard first”: section 7.3 permitted design: "This is a choice for the instance kinds. The core permits either.".
- Line 406: “A guarded sub is the instance itself, not a node in front of it;”: section 7.3 permitted design.
- Line 407: “a collection is a node whose result declares its elements, and which reads the count;”: section 7.3 permitted design.
- Line 408: “declarations with one name under mutually exclusive guards (the arms of a `match`) are one such node, which reads the guards and chooses the declaration, so the name has one path.”: section 7.3 permitted design.
- Line 410: “The instance that contains a guarded member reads no guard. This is a choice for the instance kinds. The core permits either.”: section 7.3 permitted design.
- Line 320: “Every kind gets this test.”: names the check for R05 and R06 (the two-places test), not a separate requirement.
- Line 72: “reading a binding that was not set answers "absent"”: agreement between a declaring kind and the kind it declares; no failure marks a missing binding. Left out as a description; the critic's confidence that it is a requirement was low.
- Lines 81, 96, 97, 102 and 525 (five units of the earlier list of 68): they give the shape of the kind interface, or a cost consequence, and ask nothing of what the author supplies.

## 5. The detail behind each row

One block per row: the contract's words, the reason for the mark, what the requirement is for, a breach, the check with its evidence, and what the team's critic changed. "Note for review" lines were written for Leo before his review and are kept as written.


### Chunk A. The ten obligations of section 2.2, clause by clause

#### R01a. every kind

O1. A body learns only through cx: no global, thread-local, clock, file, environment variable or engine table, and nothing about its own declaration except through reads.

> Line 106: “No global, no thread-local, no clock, no file, no environment variable, no engine-level table”

- **Also relied on at lines:** 50, 191, 309, 378, 430, 455, 456, 458, 515
- **Mark:** **a** answer; also b
- **Why that mark:** Plain interpreter: a body that reads a clock, a file, or a global that another body wrote gives an answer that changes with the time, the machine or the order of demands, which G0 (line 526) rules out. So the definition itself needs it: a. Also b: a stored result outlives the thing it secretly read and is found again after that thing changed, because no recorded read ever changes. Nothing refuses a breach: the compiler stops no static, thread-local, clock or file.
- **What it is for:** Everything a body uses must come through a read the core records. A body that takes anything from elsewhere gives answers that can change with the time, the machine or what ran before, and the core cannot know to work them out again.
- **A breach:** A kind stamps its result with the time it ran. Two fresh evaluations of one snapshot give two answers; in a session the store keeps the first stamp and every identical instance, and every later snapshot, shows it.
- **Check:** The order check (the same demands in another order on a fresh core) and the debug mode's sampled re-run expose a source that varies between runs. A source that stays the same between the two runs (a file, an environment variable) is not exposed by anything. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/debug_mode.rs::debug_mode_catches_a_false_determinism_claim; crates/reify-eval-instances/tests/corpus_runner/evaluate_step.rs::every_ready_entry_answers_as_it_expects
- **Doubt:** The toy kind the order check uses under the label 'it breaks O1' (Turnstile) learns, through a section, from a counter left in its resource. A section is 'through cx', so by the letter that kind breaks U1 and not O1.

#### R01b. every kind

O1. A body learns only through cx: no global, thread-local, clock, file, environment variable or engine table, and nothing about its own declaration except through reads.

> Line 106: “nothing about its own declaration except through reads”

- **Also relied on at lines:** 50, 191, 309, 378, 430, 455, 456, 458, 515
- **Mark:** **c** cannot break silently (cannot be written); also b
- **Why that mark:** The handle a body is given (cx.rs::Cx) has read, read_all, child, suppose, exclusive and cancelled, and no call that returns its declaration, its bindings or its path. The breach cannot be written, and that is the whole clause: c. What this protects is the store (also b): a result is filed under what was read, so a body that knew its place or its bindings without a recorded read would hand one place's result to another. The plain interpreter would be right either way, since a declaration is fixed by the snapshot.
- **What it is for:** A body cannot see where it is or what its inputs are bound to; it can only read through them. So a result depends on what was read and not on the place, which is what lets one stored result serve every identical place.
- **A breach:** None can be written: there is no call on the body's handle that returns its declaration or its path.
- **Check:** The shape of the interface: Cx holds a mailbox and a cancel flag and nothing else. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/cx.rs::Cx

#### R02. every kind

O2, first clause. A body makes one request at a time.

> Line 107: “It makes one request at a time.”

- **Also relied on at lines:** 175
- **What the text says the core does:** A body that makes a second request before the first is answered ends with a failure.
- **Mark:** **c** cannot break silently (ruled refusal)
- **Why that mark:** The core refuses: a second request posted before the first is answered ends the run with Failure::TwoRequestsAtOnce (one slot in mailbox.rs; executor.rs::advance ends the run), for every kind, and the refusal covers the whole clause. It is the first of the two refusals of ruling 2.3 (2026-12-07). On 'never a wrong answer': the failure is an ordinary stored outcome, filed under the reads made before it, and it is a right answer in G0's sense. A request is posted on a body's first poll and never served early, so whether a body asks twice at once is fixed by its code and its reads, and a fresh evaluation ends the same way. It stays right only while the kind's ID and VERSION still name that code (R19).
- **What it is for:** A body asks the core for one thing at a time (several things go in one batched read), so that what it read has one order, which its result is stored under. A kind that asks for two things at once does not get a wrong value: its node answers a named failure.
- **A breach:** A body awaits read(a) and read(b) joined together. On its first step the second ask finds the slot taken; the run ends with the failure 'two requests at once', which is stored under the reads made so far and given to every reader, each of which answers 'blocked by' it.
- **Check:** The refusal itself, in the core's mailbox, for every kind. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/tests/eval_core/bodies.rs::a_body_that_makes_two_requests_at_once_ends_with_a_failure
- **Doubt:** The failure is filed like one that follows from the inputs, though it follows from the kind's code. Nothing wrong comes of that unless the body is repaired without a new VERSION and meets a store from the old build.

#### R03a. every kind

O2, second clause. Run again from the start and given the same answers, a body makes the same requests in the same order.

> Line 107: “Run again from the start and given the same answers, it makes the same requests in the same order.”

- **Also relied on at lines:** 176, 213, 347, 381, 392, 441, 513
- **Mark:** **a** answer; also b
- **Why that mark:** In the plain interpreter no body is run twice, so the clause matters there only because requests show in answers: a child a body declares is a path that exists, and a read can close a ring that answers 'cycle'. A body whose requests differ between two fresh evaluations of one snapshot gives different answers: a by the test. But it can differ only by learning something outside its answers, so in the plain interpreter every breach is also a breach of R01a (or, through what it was given from last time, of R04). Its own work is for the engine (also b): a stored result is applied in place of a run because the run would ask the same things (line 286), a dropped body is run again (lines 175, 212, 510), an inherited child is declared again 'as the run would declare it (O2)' (line 389), and 'Not filing is always correct: the caller's body runs again' (line 378).
- **What it is for:** Given the same answers, a body always asks for the same things. The core relies on this whenever it stands in for the body: when it applies a stored result without running it, runs it again after dropping it, or declares its children again after an edit.
- **A breach:** A body reads x and then, on some runs only, also reads y (it iterates a hash map whose order changes from run to run and stops early). The run whose result is stored did not read y. After y changes the core sees nothing that node read change and keeps the old answer; a fresh evaluation whose run does read y gives another.
- **Check:** The debug mode's sampled re-run replays the first run's answers and reports a request that differs. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/debug_mode.rs::a_rerun_that_asks_otherwise_than_its_first_run_is_reported
- **Doubt:** The sampled re-run runs only bodies that claimed deterministic; the instance crate turns it on in one unit test only, not over its corpus.

#### R03b. every kind

O2, second clause. Run again from the start and given the same answers, a body makes the same requests in the same order.

> Line 107: “Run again from the start and given the same answers, it makes the same requests in the same order.”

- **Also relied on at lines:** 176, 213, 347, 381, 392, 441, 513
- **Mark:** **cost**
- **Why that mark:** The plain interpreter keys nothing on the order of reads: the same reads in another order give the same answer (the one ordering that matters to meaning, ordinary reads before the first view, is O9's refusal). The store does: a result is filed 'under a hash of its recipe and the content of each thing it read, in the order read' (line 285), and where reads depend on values 'the store is a decision tree' by order (line 288). So b, as the review of 2026-12-07 suggested. Traced in store.rs: the first request filed at a key stays, so a run that asks the same things in another order files its result where no lookup looks. That is lost reuse and a report from the re-run check, not a wrong answer (also cost).
- **Changed after the critic:** Marked b by the marking seat on a trace of the store alone. The critic traced the other paths (a lookup that misses, joining a run in progress, confirmation after an edit, re-declaring a child) and found no wrong answer from order alone where the set of requests is the same; order matters to the core only because a later request may depend on an earlier answer, and that is R03a.
- **What it is for:** A result is stored under what its body read, in the order it read it. A body that asks for the same things in a changing order files the same work under several keys and is not found again.
- **A breach:** A body collects its inputs in a hash map with a random seed and reads them in the map's order. Each run files its result under another chain of reads; the next lookup follows the first chain filed, finds nothing at its end, and the body runs again.
- **Check:** The debug mode's sampled re-run compares each request with the first run's, in order. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/debug_mode.rs::a_rerun_that_asks_otherwise_than_its_first_run_is_reported
- **Tested:** On 2026-12-16, `crates/reify-eval-core/tests/eval_core/reordered_reads.rs::a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_lookups_that_miss`, `crates/reify-eval-core/tests/eval_core/reordered_reads.rs::a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_a_joined_run_in_flight`, `crates/reify-eval-core/tests/eval_core/reordered_reads.rs::a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_through_confirmation_after_edits`, `crates/reify-eval-core/tests/eval_core/reordered_reads.rs::a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_where_its_child_is_declared_again` and `crates/reify-eval-core/tests/eval_core/reordered_reads.rs::a_kind_asking_in_another_order_on_each_run_is_answered_as_fresh_when_its_body_is_dropped_and_run_again` showed that a kind that asks for the same things in another order on every run answers as a fresh evaluation through a lookup that misses, a joined run in flight, confirmation after an edit, a child declared again, and a body dropped and run again, and costs only body runs.
- **Doubt:** Answered on 2026-12-16 by the Tested bullet above, whose tests go through confirmation after an edit and a joined run in progress. It read: "Traced through store.rs only. If confirmation after an edit (confirm.rs) and joining a run in progress (in_progress.rs) are as forgiving, the order clause is cost and not b; not traced."

#### R04. a kind that uses previous

O2, third clause. What a body was given from last time may change what it asks through a view, never its other requests.

> Line 107: “What it was given from last time (5.7) may change what it asks through a view, never its other requests.”

- **Mark:** **b** store
- **Why that mark:** The plain interpreter evaluates one snapshot from scratch and has no last time, so the clause cannot show there: not a. It is for an engine with history. G0 lets a result made with the help of last time stand as 'not deterministic' and hands it to the fresh evaluation (line 526); this clause keeps that exemption from reaching anything else: the reads outside views are what the result is filed under and what is re-checked after an edit, and a child a run declares is a path that exists, which the handed-over result does not carry (line 269). Trial reads may vary because the store keeps several records of what trials rested on, 'and any that applies is an acceptable answer' (line 379).
- **Changed after the critic:** The two marking seats applied the test differently to the rows about what was there last time. One ground is now used: R04 is b (last time is kept state, which a store-free interpreter does not have); R37 to R41a are a on the ground of G0's second sentence, line 526, which makes 'within its kind's tolerance of one computed cold' part of what a right answer is.
- **What it is for:** A body may use what its node answered last time only to steer its trials (where a solve starts). Its ordinary reads and the children it declares must not change with history, or which paths exist and what a result is stored under would depend on the session's past.
- **A breach:** A solve that finds a previous answer skips reading a tolerance setting it read on its first run. Its result is filed under fewer reads; after the tolerance is edited the core sees nothing that node read change and keeps the old answer, where a fresh evaluation reads the new tolerance.
- **Check:** Nothing, and nothing can be built yet: Cx has no previous or keep. The check that would expose it: run the body cold and warm and compare its requests outside views. Since 2026-12-13 the core crate has tests over a toy warm kind (tests/eval_core/previous.rs, previous_questions.rs); they were not surveyed row by row. Built: partly. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** Marked b on the ground that the plain interpreter has no last time; G0 as written already exempts the result itself.
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today.

#### R05. every kind

O3, first half. A result contains no path.

> Line 108: “Its result contains no path”

- **Also relied on at lines:** 54, 300, 315
- **Mark:** **cost**; also b
- **Why that mark:** Plain interpreter: it works out each place by itself and a place's path is fixed by the snapshot, so a result with its path inside is still right there: not a. The store finds one result wherever the same things were read (line 52), so the second place is shown the first place's path, and which place that is depends on which was asked first: b, as the review of 2026-12-07 suggested. Finer point (also cost): with O1 kept, a body can know its place only from what it read, for example names handed down in constants; then the two places have different keys, nothing is shared, and the breach costs the sharing of G2 and not an answer. It gives a wrong answer only where the place was learned outside recorded reads.
- **Changed after the critic:** Marked b by the marking seat. The critic: a body is given no path by the core, so with O1 kept it can know its place only from what it read; two places then have different keys and nothing wrong is shared. A wrong answer needs O1 or O7 broken as well, and those rows carry it. Alone, a breach loses the sharing between identical instances.
- **What it is for:** A result is found again wherever the same things were read, at any place. If it carried the place it was first made at, every other place that finds it would show the first place's.
- **A breach:** With O1 also broken (the place learned outside recorded reads): kept code's `self.children` evaluates to a list of path strings (line 329); of two identical brackets at root/a and root/b, b finds a's stored result and lists a's children. With O1 kept (paths handed down as constants): the two brackets have different keys and share nothing.
- **Check:** The two-places test: the same declaration evaluated at two paths, results and body runs compared. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::the_two_places_test_holds_for_every_toy_kind; crates/reify-eval-instances/tests/corpus_runner/two_places.rs::scenario_h6
- **Tested:** On 2026-12-16, `crates/reify-eval-core/tests/eval_core/path_in_a_result.rs::two_places_handed_their_own_path_answer_it_and_share_nothing` showed that two places holding the path they were handed answer their own path and share nothing, and `crates/reify-eval-core/tests/eval_core/path_in_a_result.rs::with_content_leaving_the_path_out_the_second_place_shows_the_first_place_s_path` showed that the pair with O7 broken as well shows the first place's path at the second.
- **Doubt:** The toy table has no kind that leaks a path (its one leaking kind leaks a kernel number), and the test misses a path inside a value that is not hashed by value and that the host does not show .

#### R06. every kind; in practice a kind that uses a resource

O3, second half. A result contains no address inside a live kernel.

> Line 108: “no address inside a live kernel (5.4)”

- **Also relied on at lines:** 327
- **Mark:** **a** answer; also b
- **Why that mark:** Plain interpreter: a number a kernel hands out depends on how much kernel work came before, so a result that holds one changes with the order of demands: a. This confirms the first point of the review of 2026-12-07; the check of section 5.4 evaluates the second place 'after unrelated kernel work' (line 319), in a core of its own, with no sharing involved. The number reaches the body as what a section returns, which is through cx but is no recorded read, so nothing in the key reflects it. Also b: found in a later session, in another core, or after the kernel released the thing, the number names something else or nothing.
- **What it is for:** A number a kernel hands out depends on what that kernel did before in this session. A result that holds one changes with the order things were asked for, and means nothing in another session or once the kernel has let the thing go.
- **A breach:** Toy kind LeakyShape copies the handle number its kernel minted into its result. Evaluated at a second place after unrelated kernel work, the same declaration gives another number, and the two-places check reports that the results differ.
- **Check:** The two-places test with unrelated kernel work before the second place. Built: yes. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::two_places_check_catches_resource_minted_id_in_result
- **Doubt:** The harness lives in the core crate's test binary and is not exported; reify-eval-instances has its own scenario over host answers, and no kind there uses a kernel yet.

#### R07a. every kind; in practice a kind that uses a resource

O4, the part the compiler checks. A body holds nothing shared while it waits: a section does not wait, nothing borrowed from the kernel leaves it, it does not take the body's handle, and the body holds across a wait nothing that cannot move between threads.

> Line 109: “It holds nothing shared while it waits.”

- **Also relied on at lines:** 132, 173, 511
- **What the text says the core does:** The compiler checks these (the code does not compile).; partly compiler-checked (see next entry)
- **Mark:** **d** resources
- **Why that mark:** The headline over R07b, R08 and R09. What it guards is stopping and exclusive use: a body suspended while it holds a kernel or a lock stalls every body that needs it, and on one executor thread that is a hang. No answer is at stake unless the thing held is also changed, which is R12 and R13. So d. It is not wholly 'cannot be written': the compiler refuses the four cases of R07b, but something shared that can move between threads (a hand-made flag, a lock whose guard is Send), held across a read, compiles. To have such a thing a body must take it from a global (R01a), from a resource that shares itself (R08) or from inside a value it read (R13), so the remainder is covered by those entries.
- **What it is for:** While a body waits for an answer it must hold nothing that another body may need. Otherwise the other body can never run and the evaluation hangs.
- **A breach:** A body sets a global 'busy' flag, awaits a read, then clears the flag; the body that would answer the read spins on the flag. The one executor thread never comes back. This compiles.
- **Check:** The compile tests of R07b cover four cases; two loopholes are pinned as programs that compile (R08, R09); nothing covers a shared thing that can move between threads. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/must_not_compile.rs::a_body_cannot_wait_in_a_section_or_carry_the_resource_out_but_two_loopholes_compile
- **Doubt:** No program pins a lock or flag that can move between threads, held across a read, as the two loopholes of R08 and R09 are pinned.

#### R07b. every kind; in practice a kind that uses a resource

O4, the part the compiler checks. A body holds nothing shared while it waits: a section does not wait, nothing borrowed from the kernel leaves it, it does not take the body's handle, and the body holds across a wait nothing that cannot move between threads.

> Line 109: “that the closure does not wait, that nothing borrowed from the kernel leaves it, that it does not take the body's handle with it, and that a body holds across a wait nothing that cannot move between threads, such as a standard lock guard”

- **Also relied on at lines:** 132, 173, 511
- **What the text says the core does:** The compiler checks these (the code does not compile).; partly compiler-checked (see next entry)
- **Mark:** **c** cannot break silently (cannot be written); also d
- **Why that mark:** Each of the four is refused by the compiler through two signatures: Kind::run must return a future that can move between threads, and Cx::exclusive takes a synchronous closure that owns what it captures and returns an owned value. They bind every kind in any crate, and six programs that must not compile are the evidence. 'Cannot be written' is the whole of these four: c. What they protect is exclusive use of a kernel and no stall while a body waits (d).
- **What it is for:** A kernel is used only inside a short section that cannot wait, and nothing of the kernel leaves the section. A kind that tries otherwise does not compile.
- **A breach:** A body awaits a read inside the closure it gives to cx.exclusive, or returns a reference into the kernel from it, or carries its own handle in, or holds a standard lock guard across a read. Each is a compile error (the six programs under tests/must_not_compile).
- **Check:** The compiler, by the signatures of Kind::run and Cx::exclusive. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/tests/eval_core/must_not_compile.rs::a_body_cannot_wait_in_a_section_or_carry_the_resource_out_but_two_loopholes_compile

#### R08. the author of a resource type

O4, first thing the compiler cannot check. A resource type does not hand out shared ownership of itself.

> Line 109: “a resource type does not hand out shared ownership of itself”

- **Mark:** **d** resources
- **Why that mark:** Nothing checks it, at compile time or at run time: tests/loopholes/shared_resource_out_of_section.rs compiles on purpose. Plain interpreter (one thread): a body that kept a second owner of the kernel and used it outside a section still computes the same thing, so not a; nothing here concerns stored results, so not b. What breaks is exclusive use and the kernel's own thread: the executor thread touches a kernel while another body's section is using it, or frees something on the wrong thread. That is d (threads). One caveat the four letters do not name: such a race in a kernel that is not thread-safe can also corrupt a value.
- **What it is for:** A kernel type must not give out a second handle to itself (a shared pointer, say). With one, a body can use the kernel outside its section, off the kernel's thread and at the same time as another body's section.
- **A breach:** The resource is an Arc<Mutex<Kernel>>; a section clones the Arc and returns it. The body then calls the kernel from the executor thread while another body's section runs on the kernel's thread. OCCT, which must run on one thread, is used from two.
- **Check:** None. The loophole program only shows the day the compiler starts refusing the breach. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/loopholes/shared_resource_out_of_section.rs

#### R09. a kind that uses a resource

O4, second thing the compiler cannot check. A section does not block on anything that a body or the host would have to supply.

> Line 109: “a section does not block on anything that a body or the host would have to supply”

- **Mark:** **d** resources
- **Why that mark:** Nothing checks it: tests/loopholes/section_blocks_on_a_channel.rs compiles on purpose. A section runs on its resource's thread while bodies and the host run on the executor thread. If the section blocks on something only they can supply, and they are waiting for the resource, nothing moves again. No answer is at stake; the paths stay pending for ever: d (stopping). It is the reason a solver library that calls back runs on a thread of its own with a bridge (R58).
- **What it is for:** A section must never sit waiting for something that only a body or the host can give it. The kernel's thread would hang, and everything that needs that kernel with it.
- **A breach:** A section calls recv() on a channel whose sender a body holds. The body is suspended waiting for the section; the section waits for the body. The resource thread never returns, and the core can only set the cancelled flag.
- **Check:** None. The loophole program documents that the breach compiles; the core has no timeout. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/loopholes/section_blocks_on_a_channel.rs

#### R10. every kind

O5, first clause. A body stops: it bounds its own work.

> Line 110: “It bounds its own work”

- **Also relied on at lines:** 430, 476
- **Mark:** **d** resources
- **Why that mark:** About stopping: d. One thread runs every body and cannot interrupt one, so a body that does not end stops every answer; the plain interpreter with such a body gives no answer, not a wrong one. How a body bounds itself is not free, though: a bound by the clock would make the answer depend on the machine (R01a), so the bound is a count of its own work, read as a setting where it is configurable (R54). No check exists: budget.rs counts paths resolved, not a body's work.
- **What it is for:** A body must end by itself, by a count of its own work. The core has one thread for all bodies and cannot interrupt one, so a body that does not end stops every answer.
- **A breach:** A solve body loops until its residual is below a tolerance it can never reach. The executor thread never returns from that body; no other body runs, and no budget can end it (the built budget counts paths resolved, not time).
- **Check:** None. No test has a body that does not end, and the core never interrupts a synchronous loop. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** By the letter of the a-test a body that never stops leaves the plain interpreter's answer undefined; marked d because no answer, right or wrong, is ever given.

#### R11. every kind

O5, second clause. Running out of its own bound is an outcome like any other (returned as an ordinary outcome and stored).

> Line 110: “running out is an outcome like any other”

- **Mark:** **none**
- **Why that mark:** This says what the answer is when a body reaches its own bound: a failure outcome (section 9, line 486: 'a failure, with a structured description: a kernel error, a body's own limit'), stored and found like any result. The core needs nothing here of a kind: it works the same whichever channel the body uses. So meaning; it confirms the review of 2026-12-07. Owner: the contract's own definition of an outcome (section 9), carried out by each kind. It is sound only because the bound follows from the inputs (R54, R01a); a bound that did not would fall under R23.
- **Changed after the critic:** Says what an answer is (running out of its own bound is an ordinary outcome); the duty inside it, to return it as an outcome and not as a failure outside the inputs, is R23's.
- **What it is for:** When a body reaches its own work limit, that is the node's answer: a failure that is kept and found again, not a crash and not an error of the session. Otherwise the long work would be run again every time the node is asked for.
- **A breach:** A solve reaches its iteration limit and reports it as a failure outside the inputs. Nothing is stored; the path stays pending with an error, and every later request runs all the iterations again, where the contract says the node's answer is the failure 'limit reached'.
- **Check:** not surveyed (the survey of checks covers only 'it stops'). The check that would expose it, per kind: at its limit the body's answer is a failure outcome, and asking again runs no body. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** This clause sits in the list of obligations but says what an answer is; it is R23's rule applied to a body's own limit.

#### R12. every kind

O6, first clause. A body does not change what it read.

> Line 111: “It does not change what it read.”

- **What the text says the core does:** The core cannot enforce this. Evaluating the same demands in another order, on a fresh core, exposes it.
- **Mark:** **a** answer; also b
- **Why that mark:** The plain interpreter gives each place one result and hands it to every reader of that place: it never re-runs a body, and line 277 says 'Every reader in a snapshot sees the same one'. If reader A changes the value it read, reader B of the same place sees the change or not according to which of them ran first, so B's answer depends on the order of demands: a. The cautions' sentence that O6 is 'visible only because results are shared' holds only if 'shared' means shared between the readers of one place, which needs no store; O6 would be store-only only for an interpreter that worked a place out again for each reader. The contract's own check is this test: 'Evaluating the same demands in another order, on a fresh core, exposes it' (line 111). Also b: the changed result is then found by identical instances and inherited by later snapshots.
- **What it is for:** A value a body reads is the same value every other reader is given. A body that alters it, directly or by a kernel call that changes the thing in place, changes what the others see, according to who ran first.
- **A breach:** Toy kinds Marks and Examines read one shape. Marks marks the shape in the toy kernel; Examines reports whether it is marked. Asked in one order the session says 1; a fresh core asked in the other order says 0.
- **Check:** The order check: the same demands in another order on a fresh core. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/sequences/order.rs::order_check_detects_result_mutated_through_exclusive_resource
- **Doubt:** This is the reader's half of R13, which says the same of everyone. For the real kinds the order check compares host answers over the corpus entries only.

#### R13. every kind; in practice a kind that uses a resource

O6, second clause. A result is immutable once returned, including through a kernel.

> Line 111: “A result is immutable once returned, including through a kernel.”

- **Also relied on at lines:** 515
- **What the text says the core does:** The core cannot enforce this; a fresh-core reordering exposes it.
- **Mark:** **a** answer; also b
- **Why that mark:** The general form of R12: it binds whoever could change a returned result, the kind that made it and any later section on the same kernel included. Same test: the plain interpreter has one result per place, read by all that place's readers, so a change after it was returned is seen by some readers and not others according to order: a. Also b: the store, the index of every live snapshot and every identical instance hold that one result.
- **What it is for:** Once a body has returned a result, nothing may change it: not the kind that made it, not a reader, not a later kernel call on the same thing. Every reader, now and in later snapshots, is given that same result.
- **A breach:** A mesher tessellates a shape it read, and the kernel keeps the triangles on the shape itself. A later body that measures the same shape gets another number than on a core where the mesher had not run. (After the PRD's kernel-repeatability test, section 16: tessellate fine, then coarse, and compare with a fresh coarse one.)
- **Check:** The order check: the same demands in another order on a fresh core. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/sequences/order.rs::order_check_detects_result_mutated_through_exclusive_resource
- **Doubt:** Whether state a kernel keeps on a shape (cached triangles) counts as changing the result is the PRD's open item on kernel repeatability (section 16).

#### R14. every kind

O7, first clause. content covers everything a reader can see of the result.

> Line 112: “`content` covers everything a reader can see of the result.”

- **Also relied on at lines:** 295, 327, 347
- **Mark:** **b** store
- **Why that mark:** Looked for any use of a kind's content in the definition itself and found none. The plain interpreter never asks a kind for a content. Section 6 decides what depended on a view by what was read, not by comparing contents, and 'Two things with equal content at different paths' (line 369) speaks of stored results. Every use is the engine's: the key (line 285); going on to a node's readers 'only if the node's content changed' (line 268); a child's declaration read with 'its own content' (line 397); the members of a view-opener's record, kept 'with its content' (line 374); the bits the re-run check compares (line 344). So b, as the review of 2026-12-07 suggested. One more thing rests on it that is not an answer: the checks compare by content, so a content that leaves a field out hides the difference from them too.
- **What it is for:** The core decides whether to work a reader out again by comparing a hash the kind gives for its result. If the hash leaves out something a reader uses, a change in that thing goes unseen and the reader keeps its old answer.
- **A breach:** Kept code: a volume mesh's content hash leaves out which face each node lies on, while FEA reads it (line 326). After an edit that changes only that record the mesh has the same content, FEA is not run again and shows the old field, where a fresh evaluation gives the new one.
- **Check:** No general check that equal content means an equal visible result. Per type in reify-eval-instances: the member table does not compile if a field is not hashed, and named types have one unit test each. An edit sequence compared with a fresh evaluation exposes a breach when an edit changes only the part left out. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/src/content.rs::tests::a_member_table_differing_in_one_thing_has_another_content; crates/reify-eval-instances/tests/corpus_runner/edit_sequence.rs

#### R15. every kind

O7, second clause. A part of a result that should not disturb its readers when it changes is a separate node (it may not simply be left out of content).

> Line 112: “If part of a result should not disturb its readers when it changes, it is a separate node.”

- **Mark:** **cost**. Not a separate requirement (see R14)
- **Why that mark:** Two halves. The ban (do not get undisturbed readers by leaving a part out of the content) is R14 again. The rest says how to get them properly: make the part a node of its own. A kind that does not split loses only early cutoff: its readers run again on a change they do not use. None of c, a, b, d fits; cost.
- **What it is for:** If readers should not be worked out again when some part of a result changes, that part must be a node of its own; it may not simply be left out of the hash. A kind that keeps everything in one result only causes extra work.
- **A breach:** An instance kind keeps a display colour in the same result as its dimensions. Changing the colour changes the content, and every node that read a dimension runs again and gives what it gave before.
- **Check:** not surveyed. A counter test in the manner of G1's second case ('changed so that an intermediate result stays the same (no growth)', line 519) would show the extra runs. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** Its binding half is R14. The rest is advice on how to keep early cutoff: no answer and no promise of the core other than reuse depends on it.
- **Note for review:** Design advice inside the list of obligations; its binding half is O7's first sentence.

#### R16. every kind

O8. A body says truthfully whether its result is deterministic.

> Line 113: “It says truthfully whether its result is deterministic.”

- **Also relied on at lines:** 297, 345, 347, 382, 435, 515
- **Mark:** **a** answer; also b
- **Why that mark:** Confirms the third point of the review of 2026-12-07. G0 (line 526) excepts only results that are not deterministic and hands the fresh evaluation exactly those, and which those are is known only from the claim (line 349: 'a host that selects the results not claimed deterministic'). A body that claims deterministic and is not gives two fresh evaluations of one snapshot different answers with no exception to cover them: a. Also b: such a result gets a content with no nonce (line 295), so after a trim 'nothing computed from the old one can be mistaken for something computed from the new' (line 297) no longer holds. The lie the other way (claims not deterministic, and is) costs only reuse. In practice the claim is about sections: what a kernel or library returns is no recorded read, so the claim is the only statement that it is fixed by what was read.
- **What it is for:** A body says with each result whether the same reads always give the same bits. The core, and the test that compares the core with a fresh evaluation, treat a result claimed deterministic as fixed by what was read; a false claim makes two evaluations of one design disagree with nothing to say which is right.
- **A breach:** Toy kind Growing returns the number of its run on this thread and claims deterministic. The sampled re-run gets other bits and reports the claim false.
- **Check:** The debug mode's sampled re-run (Builder::rerun_claims), and an always-on report when a run finishes at a key already holding another content. Both only report an event; the held answer stands. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/debug_mode.rs::debug_mode_catches_a_false_determinism_claim
- **Doubt:** Since task #10665 (landed 2026-12-13/14) the instance crate's corpus runner builds every core in the core's debug mode and keeps what the core reports, so a false claim the core reports is no longer dropped there. The re-run of a sample of bodies that claimed determinism is still turned on in that crate only in one unit test, not over the corpus. For a result not hashed by value only the requests are compared.

#### R17. a kind that opens a view

O9. A body that opens a view makes every other read first.

> Line 114: “If it opens a view, it makes every other read first.”

- **Also relied on at lines:** 270, 377, 380, 381, 383, 456
- **What the text says the core does:** A read outside the view after that ends its run with a failure.
- **Mark:** **c** cannot break silently (ruled refusal)
- **Why that mark:** The core refuses: any read or child declaration after the body's first suppose ends the run with Failure::ReadOutsideView (executor.rs::advance), for every kind. It is the second refusal of ruling 2.3 and covers the whole clause (a section after a view is not a read and is allowed). On 'never a wrong answer': it holds. The run is filed nowhere (line 378: 'or broke O9'), so the body runs again wherever it is asked for and ends the same way; a fresh evaluation gives the same failure. What the refusal protects: the record of what the trials rested on is 'the last step of the caller's chain (O9)' (line 374), and whether a view-opener under an outer view follows it is decided 'by what it has taken in: its declaration and every read before that view' (line 380).
- **What it is for:** A body that tries things out through views must do all its ordinary reading first. What it read before its first view is what its result is stored under and what decides which outer trial it follows. A kind that reads afterwards gets a named failure, not a wrong value.
- **A breach:** A solve opens a view, reads a trial through it, then reads a tolerance setting directly. That read ends the run: the solve answers 'read outside view', nothing is stored for the run, and its readers answer 'blocked by' it.
- **Check:** The refusal itself, in the core's executor, for every kind. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/tests/eval_core/views.rs::read_outside_view_after_opening_it_fails_the_run

#### R18. a kind that uses a resource

O10. What a body makes inside a resource and keeps, it wraps with hold, so that it is released when nothing holds it.

> Line 115: “What it makes inside a resource and keeps, it wraps”

- **Also relied on at lines:** 335
- **What the text says the core does:** The core cannot check this.
- **Mark:** **d** resources
- **Why that mark:** About release. A thing made in a kernel and kept without the wrapper is invisible to the core (held.rs counts only wrapped things), so nothing hands it back to the kernel's thread when the last holder lets go, and the kernel's memory grows for the whole session. No answer is at stake: d. The contract says the core cannot check it, and no test has a kind that forgets. A side effect: an unwrapped thing also escapes the check that a held thing is read only on a resource that reaches it (R56).
- **What it is for:** Anything a body makes inside a kernel and keeps in its result must be put in the core's wrapper, so that the core gives it back to the kernel when no one holds the result any more. Unwrapped, it is never freed.
- **A breach:** A shape kind returns a raw kernel handle in its result. The store drops the result when it trims; the shape stays in the kernel. Ten thousand edits later the kernel holds ten thousand dead shapes.
- **Check:** None for a thing that was not wrapped. For toy kinds that do wrap, the count of live wrapped things shows a leak. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/src/held.rs

#### R77. the author of a resource type

O11 (added 2026-12-13). A resource keeps no held thing: not in its state, in state it shares, in a thread-local, or by what a release leaves in it.

> Line 116: “O11. A resource keeps no held thing”

- **What the text says the core does:** The core cannot check this, and 5.5 says what a breach costs.
- **Mark:** **d** resources
- **Changed after the critic:** Row added on 2026-12-14 when the list was brought up to main `e35b6afa25`. No seat reviewed it.
- **What it is for:** A thing made inside a kernel is given back to the kernel when its last holder lets go. A kernel that itself keeps such a thing is one more holder that never lets go: the thing, the kernel and its thread stay until the process exits.
- **A breach:** A kernel type caches every shape it made in a table of its own. After the host lets go of every answer and drops the core, the shapes are still held by the table, so the kernel's thread never ends. (The contract's case, 5.5.)
- **Check:** Per resource: with every thing let go, dropping the core drops the resource before the drop returns. The core also counts, for the whole process, the resources still waiting after their core is gone. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/past_the_core.rs::a_core_dropped_once_its_host_let_go_of_every_answer_releases_and_tears_down_its_kernel_before_the_drop_returns; crates/reify-eval-core/src/past_core.rs::resources_waiting_past_their_core
- **Note for review:** Leo's ruling of esc-11803-1 (2026-12-13), built by #11887; it landed after the list was first taken. Each real kernel owes this test, and it arrives with the geometry design (#10611). The ten are now eleven.


### Chunk B. Every kind: requirements outside the ten

#### R19. every kind

The author raises the kind's VERSION when the body's meaning changes.

> Line 85: “bumped when the body's meaning changes”

- **Also relied on at lines:** 379
- **Mark:** **b** store
- **Why that mark:** The plain interpreter has no store, so a version means nothing to it: not a. The rule matters where a result outlives the code that made it: a core built on a store that already holds results (line 164), and a view-opener's record, which is applied without running the kinds that took part, 'so their kinds' versions, which 5.3 puts in every key, would otherwise enter nowhere' (line 376). So b. Within one build the version cannot change, so today it bites only across builds or between two cores that register different code under one id.
- **What it is for:** A stored result is found again by the kind's id and version. If the author changes what the body computes and leaves the version as it was, results made by the old code are taken for the new code's.
- **A breach:** Kind Area, version 1, computes w*h. The author changes it to w*h/2 and leaves the version at 1. A core built on a store handed over from the old build answers 6 for w=2, h=3, where the definition gives 3.
- **Check:** None for the author's duty: no hash of the body, no ratchet. Only the core's half is tested (a raised version finds none of the old results: seeding.rs::a_kind_with_the_same_id_and_a_higher_version_finds_none_of_the_first_kind_s_results). Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** 'The body's meaning' has to cover content, declares, steps and the result type too (a seat's note: a changed result type under an old version panics in the core); the comment names only the body.
- **Note for review:** Should join the list of obligations: it binds every kind, a breach gives a wrong answer from a handed-over store and through the stored records of solves (line 379), and it is stated only in a code comment while line 104 calls O1 to O10 the whole.

#### R20. a kind that calls an outside engine

The version of each outside engine a kind calls enters its recipe and so every key.

> Line 71: “the versions of any engine outside the language that the kind calls”
> Line 308: “The kind's id and version, and the version of each outside engine it calls.”

- **Mark:** **b** store
- **Why that mark:** Same ground as R19: only a result that outlives the engine build that made it is at risk, so b. As written it cannot be met. Lines 71 and 307 put the versions of outside engines in the recipe and so in every key, but the crate's recipe (recipe.rs) holds the kind's id and version only, and the Kind interface has no member for an engine. A kind can meet the intent today only by reading a version setting through cx (line 186 lists such settings) or by folding the engine's version into VERSION, and the text asks for neither.
- **What it is for:** A result made by calling an outside engine (a kernel, a mesher) must not be found again once that engine has been replaced by another version.
- **A breach:** A mesh kind calls gmsh and reads no version setting. Gmsh goes from 4.15 to 4.16 and the kind's VERSION stays. A core built on a store handed over from the old build finds the 4.15 meshes under unchanged keys, while a fresh evaluation meshes with 4.16.
- **Check:** not surveyed (no item in the survey of checks; the searching seat read recipe.rs and kind.rs). The check that would expose it: two cores on one store whose kinds call different engine versions; the second must find nothing. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** The text says engine versions are in the recipe; the built recipe has no place for one and nothing says who puts it there. Decide whether it is the core's (a member of the kind interface) or a duty on the kind (read a version setting); in the second case it belongs in the list with R19.

#### R21. every kind

A kind's ID is its own: no other kind has it.

> Line 84: “both enter every key of this kind”

- **Mark:** **b** store; also c
- **Why that mark:** Within one core the builder refuses a second kind under an id already taken (kinds.rs::Kinds::add returns DuplicateKind), so there a breach cannot go wrong, and the plain interpreter, which is one core, is covered: c for that part. Nothing checks two cores built on one store, or two builds: there one kind's id and version find the other's results. That part is b, and it is the part left open, so b is the primary mark. There is no clause to cut: the requirement is only implied by 'both enter every key of this kind' (line 84).
- **What it is for:** A kind's id, with its version, is what its results are stored under. Two different kinds under one id would find each other's results.
- **A breach:** Core 1 registers a kind 'area' that multiplies. Core 2, built on core 1's store, registers another kind under 'area', same version, that adds. Core 2 finds 6 for inputs 2 and 3 where its own body gives 5; if the two result types differ the core panics instead.
- **Check:** Within one core, the builder's refusal. Across cores on one store, nothing. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/building.rs::a_second_kind_under_one_id_is_refused_naming_the_id
- **Doubt:** DuplicateKind is an error when a core is built, not a failure of a run, and is not on ruling 2.3's list of two refusals.
- **Note for review:** Stated nowhere as a requirement. It is the other half of R19 (id and version together must name one body) and could be one obligation with it.

#### R22. every kind

content returns the hash of the value where hashing is cheap, and None only where the result is not sensibly hashable.

> Line 92: “The content of a result, where hashing it is cheap. None: not sensibly hashable (5.2).”
> Line 295: “the hash of the value, tagged with its type”
> Line 296: “the hash of the key it was produced under, plus a nonce if it is not deterministic”

- **What the text says the core does:** the core fixes the content when the result is produced (line 298)
- **Mark:** **cost**. Not a separate requirement
- **Why that mark:** Mostly a description of the interface. The choice it leaves the author cannot make an answer wrong: with None the content is made from the key, which is right and only loses early cutoff through that result (line 303). What is required of a hash where one is given is R14 (it covers what a reader sees) and U3 (it depends on the value alone). The type tag and the nonce are the core's doing. None of c, a, b, d fits; cost.
- **What it is for:** A kind chooses whether its result is hashed by its value or stands for 'whatever these reads give'. Choosing the second for a value that is cheap to hash only costs work: readers run again when the inputs change and the value comes out the same.
- **A breach:** A kind that returns a small integer gives no content. Its inputs change and it returns the same 4; every reader runs again, where a hash of 4 would have stopped the work there.
- **Check:** not surveyed. A counter test in the manner of G1's second case (an intermediate result stays the same: no growth) would show it. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** A description of the interface plus a choice that costs only reuse; nothing beyond O7 (R14) is asked.
- **Doubt:** With None the sampled re-run compares requests only (line 344), so a kind that hashes nothing by value also escapes most of the check of R16.
- **Note for review:** Not a requirement beyond O7: a description of the interface plus a choice that costs only reuse.

#### R23. every kind

A body returns a failure as an outcome only when it follows from the inputs. A failure that does not (out of memory, a passing kernel fault) is returned in place of an outcome and is never stored.

> Line 496: “A failure that does not follow from the inputs is not an outcome: cancelled, out of memory, a request's budget exhausted.”
> Line 496: “A body whose own work fails this way (a section that ran out of memory) returns that in place of an outcome.”

- **Also relied on at lines:** 89, 494
- **What the text says the core does:** Each demanded path that needed it is reported to the host as pending, with the error; other paths unaffected unless it was the request's own budget.; Nothing is stored for it, nor for anything that read it; a reading body is dropped; each demanded path that needed it is reported to the host as pending with the error.
- **Mark:** **a** answer; also b
- **Why that mark:** Plain interpreter: a body that reports a passing fault (memory ran out) as its outcome gives the design a failure that a second evaluation of the same snapshot would not give. The answer depends on the moment: a. Also b, the ground the text itself gives: 'Otherwise one bad moment would be found by every identical instance and inherited by every later state' (line 493). The types keep the two sorts of failure apart (Produced::Outside against an outcome that is a failure), but which one a fault is, is the author's choice and the core takes it on trust. The other direction (a failure that does follow from the inputs, reported as outside) loses the stored failure and leaves the path pending: R11's case.
- **What it is for:** A failure that comes from the design (a degenerate shape) is the node's answer and is kept. A failure that comes from the moment (memory ran out) must be reported the other way, so that nothing is kept and the work is tried again. The author chooses which, and the core believes it.
- **A breach:** A shape kind's section gets an OCCT error caused by memory pressure, and the body returns it as an ordinary failure. The failure is stored under the key, found by every identical instance and inherited by every later snapshot, while a fresh evaluation answers the shape.
- **Check:** The compiler keeps the two types apart, so an outside failure cannot be stored. Nothing checks which one a body picks. The sampled re-run would catch a passing failure stored with a claim of determinism, if a host turned it on. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/src/produced.rs::Produced; crates/reify-eval-core/tests/eval_core/bodies.rs::a_body_whose_own_work_fails_outside_the_inputs_is_reported_pending
- **Doubt:** Of line 493's three examples, 'cancelled' and 'a request's budget exhausted' are the core's own; only 'a body whose own work fails this way' binds a kind.
- **Note for review:** Should join the list of obligations: it binds every kind, changes answers, is written as a fact, and the author's choice of channel is unchecked.

#### R24. every kind

A body that reads a failed input normally returns "blocked by the failure at this ref".

> Line 494: “A body that reads a failed input normally returns "blocked by the failure at this ref"”

- **What the text says the core does:** Also a stored result; the chain to the root cause is the recorded reads.
- **Mark:** **layer**. Not a separate requirement
- **Why that mark:** 'Normally' binds nothing. Whatever a body does with a failed input (answers 'blocked by' it, or goes on without it), its result is still fixed by what it read, so neither the plain interpreter nor the store is put at risk: not a, not b. The sentence says how failures travel through a design, so that the chain to the cause can be followed through the recorded reads. That is meaning, owned by each kind's design; the PRD (section 14) ties it to the language's rule that an undefined value has a known cause. The core supplies the failure (Failure::BlockedBy) and no more.
- **What it is for:** When something a node needs has failed, the node normally answers 'blocked by that failure' and not a value, so the user can follow the chain back to the cause.
- **A breach:** A cell kind that reads a failed width uses 0 in its place. Its answer is the same on every core, and it is a value where the design's author expected to be told that the width failed.
- **Check:** not surveyed. Per kind: the expression adapter's corpus has cases whose expected answer is 'blocked'. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus/evaluator-reads/cycle-through-and-operand-cannot-be-caught.toml
- **Not a separate requirement:** "Normally" binds nothing: as worded no promise and no answer depends on it.
- **Note for review:** Not a requirement as worded ('normally'): either it is a convention, or how far it reaches needs stating; R34 says the same of expressions with 'cannot'.

#### R25. every kind

Diagnostics are part of a result (not a side channel).

> Line 506: “**Diagnostics** are part of a result.”

- **Mark:** **b** store
- **Why that mark:** Plain interpreter: every body runs, so diagnostics sent some other way would still all appear: not a. With the store, a result found again is shown without running its body, so only what is in the result is shown; a diagnostic outside it would appear or not according to what happened to be stored: b. Being part of the result, a diagnostic also falls under R14 (line 294: 'a verdict with its diagnostics').
- **What it is for:** What a body has to tell the user about its result travels inside the result. A result is often found in the store without the body running again; anything the body said on the side would then be missing.
- **A breach:** A constraint kind prints its warning to a log and returns a bare verdict. The first bracket shows the warning. The second, identical bracket finds the stored verdict; its body never runs and no warning appears.
- **Check:** not surveyed. The two-places test would expose it if it compared the diagnostics shown at the second place, which is found in the store. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** Line 512 ('Bodies interact only through `cx`') may be read as already saying this; the lead filed that line under R01, which is about what a body learns.
- **Note for review:** Could join the list: O1 says a body learns only through cx, but no obligation says a body tells the world only through its result; this sentence is the one place that does, for diagnostics.

#### R26. every kind

A result does not show how it was reached: no iteration count, no "was warm started".

> Line 354: “A result does not show how it was reached.”
> Line 315: “nothing about how a value was reached”

- **Mark:** **b** store; also cost
- **Why that mark:** Plain interpreter: it has no last time and computes cold, so an iteration count is fixed by the snapshot: not a. With history it is not: a run started from last time's answer takes another count, and 'was warm started' is the history itself. G0 lets a result that is not deterministic stand for any acceptable one (line 346) within its kind's tolerance (line 526); a field that records how the result was reached lies outside any tolerance, and through it a reader's answer would depend on the session's past. So b, with R36 to R41. For a body that is deterministic the count is harmless to answers, but it sits in the content and disturbs readers when only it changes: also cost. Today only that second case can occur: Cx has no previous, and no real kind returns a result not claimed deterministic.
- **What it is for:** A result says what was found, not how. Iteration counts and 'started from last time' differ between a first run and a later one; if they were in the result, what its readers see would depend on what the session did before.
- **A breach:** The kept FEA result carries an iteration count and 'was warm started' (line 351). A report node that reads it shows '12 iterations, warm' in a session and '40 iterations, cold' on a fresh evaluation of the same design.
- **Check:** None: nothing checks the shape of a result (the survey of checks). A cold run and a warm run compared field by field would expose it once previous exists. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** Should join the list, or be made part of the acceptable-result rule (R37, R41): it binds every kind and changes answers once previous exists, and it is written as a fact (the review of 2026-12-07).

#### R27a. a kind that produces verdicts or diagnostics

Verdicts and diagnostics name what they are about by ref, and a source position by its place in the declaration's tree, not by byte offset.

> Line 318: “They name what they are about by ref”

- **Mark:** **cost**; also b. Not a separate requirement (see R05)
- **Why that mark:** R05 said of verdicts and diagnostics: a ref is relative to the node and a path is not. Same test and same mark: the plain interpreter is right with a path inside; the store hands the first place's diagnostic to the second.
- **Changed after the critic:** A special case of R05 and marked as R05 is.
- **What it is for:** A diagnostic says what it is about relative to its own node, and the path is added when it is shown. A stored diagnostic is found by every identical instance, so one that named a place would name the wrong one.
- **A breach:** Kept code: a verdict's id and its diagnostic text carry cell ids (line 327). The second of two identical instances finds the first's verdict and reports the first's cell.
- **Check:** The two-places test, where the kind is in its table and the host shows the diagnostic. Built: yes. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::the_two_places_test_holds_for_every_toy_kind; crates/reify-eval-instances/tests/corpus_runner/two_places.rs::scenario_h6
- **Not a separate requirement:** R05 said again for one family of kinds; it adds nothing to it.
- **Note for review:** An instance of O3 for the verdict kinds, not a separate obligation.

#### R27b. a kind that produces verdicts or diagnostics

Verdicts and diagnostics name what they are about by ref, and a source position by its place in the declaration's tree, not by byte offset.

> Line 318: “a position in source by its place in the declaration's tree, not by a byte offset”

- **Mark:** **a** answer; also b. Not a separate requirement (see R01)
- **Why that mark:** A snapshot holds source by its meaning, with 'no comments, no whitespace, no positions', and positions are kept 'in a table that no node reads' (line 190). A body can get a byte position only from outside cx, so this is R01a for one case. Plain interpreter: two texts that differ only in spacing are one snapshot (line 192) and would give two answers: a. Also b: an edit that changes only spacing changes no input, so the stored diagnostic keeps the old position.
- **What it is for:** A diagnostic points into source by its position in the parsed tree; the position in the text is looked up when it is shown. Text positions move when someone adds a space, and the core does not see such an edit at all.
- **A breach:** Kept code: a structure value carries the byte position of its constructor call (line 328). The user adds a blank line above it; no input changes, nothing is worked out again, and the diagnostic points one line too high.
- **Check:** not surveyed. The check that would expose it: an edit sequence with a spacing-only edit, with the positions shown compared against a fresh evaluation. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** A special case of O1 (R01a), given section 3.1.
- **Doubt:** Binds the compiler and the host as much as a kind: they are the ones that keep positions out of the snapshot's inputs.
- **Note for review:** An instance of O1, given section 3.1, not a separate obligation.

#### R28. a geometry kind

A shape is in its instance's own frame; the parent places it.

> Line 316: “A shape is in its instance's own frame and the parent places it.”

- **Mark:** **cost**
- **Why that mark:** If a shape were made in the frame of the whole design, its body would have to read its placement; the placement would be in its key, identical parts at different places would each be made again, and moving a part would run the kernel again. The answers stay right, since the placement was read: not a, not b. What is lost is the sharing line 336 promises ('ten thousand identical bolts own one shape'): cost. Were the placement learned without a read, that would be R01.
- **What it is for:** A part's shape is made as if the part stood alone, and its parent puts it in place. Then identical parts share one shape, and moving a part does not make it again.
- **A breach:** A bolt kind reads its position and builds the bolt there. Ten thousand identical bolts are ten thousand kernel shapes, and sliding the bracket rebuilds every bolt on it.
- **Check:** not surveyed. The two-places test counts body runs at the second place; with the two places placed differently it would show the second run. No geometry kind is on the core yet. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** A design rule for the geometry kinds that costs only sharing; not for the list of obligations.

#### R29a. a geometry kind

Parts of a shape (a face, an edge, a mesh node's attachment, a load's target) are named relative to the description of the shape, never by a path, a definition name, or a number a kernel handed out.

> Line 317: “named relative to the description of the shape. Never by a path, a definition name, or a number a kernel handed out.”

- **Mark:** **cost**; also b. Not a separate requirement (see R05)
- **Why that mark:** R05 said of parts of a shape. Same test and same mark.
- **Changed after the critic:** A special case of R05 and marked as R05 is. No geometry kind is in the two-places table, so no check exists for this row today.
- **What it is for:** A face or an edge is not named by where its part sits in the design: the stored shape is found at every identical place.
- **A breach:** A load's target is recorded as 'root/a/plate/face 3'. The identical plate at root/b finds the stored load and applies it to a's face.
- **Check:** The two-places test, once a geometry kind is in its table. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::the_two_places_test_holds_for_every_toy_kind
- **Not a separate requirement:** R05 said again for geometry kinds.
- **Note for review:** An instance of O3, not a separate obligation.

#### R29b. a geometry kind

Parts of a shape (a face, an edge, a mesh node's attachment, a load's target) are named relative to the description of the shape, never by a path, a definition name, or a number a kernel handed out.

> Line 317: “named relative to the description of the shape. Never by a path, a definition name, or a number a kernel handed out.”

- **Mark:** **b** store; also cost
- **Why that mark:** Not in O3, which names paths and kernel addresses only. Two definitions with the same text share their results (line 416), and no name of a definition enters a key (line 310). A part of a shape named after its definition would, for the second definition, carry the first one's name: the plain interpreter is right and the store is not: b. Where the name is also in what was read (line 325: 'every compiled hash contains the name'), the two no longer share and the breach is the lost reuse line 324 reports: also cost.
- **What it is for:** A face or an edge is not named after the definition it came from. Two definitions that say the same thing share one stored result, and it can carry only one name.
- **A breach:** Kept code: a geometry value and a selector hash the name of their definition; renaming a structure, with identical inputs, turns a cache hit into a miss (line 324).
- **Check:** not surveyed. The check that would expose it: the two-places test with the second place under a definition of the same text and another name. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** Goes beyond O3: if it binds, the list of obligations does not say it (section 5.3 says it of keys only).

#### R29c. a geometry kind

Parts of a shape (a face, an edge, a mesh node's attachment, a load's target) are named relative to the description of the shape, never by a path, a definition name, or a number a kernel handed out.

> Line 317: “named relative to the description of the shape. Never by a path, a definition name, or a number a kernel handed out.”

- **Mark:** **a** answer; also b. Not a separate requirement (see R06)
- **Why that mark:** R06 said of parts of a shape. Same test and same mark: the number depends on what the kernel did before.
- **Changed after the critic:** No geometry kind is in the two-places table, so no check exists for this row today.
- **What it is for:** A face or an edge is not named by the number the kernel gave it: that number depends on what the kernel did earlier in the session.
- **A breach:** Kept code: a load's target faces, and a volume mesh's record of which face each node lies on, are kernel handle numbers (line 326).
- **Check:** The two-places test with unrelated kernel work before the second place. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::two_places_check_catches_resource_minted_id_in_result
- **Not a separate requirement:** R06 said again for geometry kinds.
- **Note for review:** An instance of O3, not a separate obligation.

#### R30. the structure value kind

A structure value is its type's qualified name and type arguments, the value of every present parameter, and every value decided at or below its instance by relative path; it holds nothing derived.

> Line 315: “A structure value is its type's qualified name and type arguments, the value of every parameter that is present, and every value decided at or below its instance, by relative path.”
> Line 315: “It holds nothing derived”

- **Mark:** **layer**; also b, cost
- **Why that mark:** This is the ruled definition of what a structure value is (Part C, line 822: ruled on 2026-11-25 with the design of the instance kinds), so meaning: owned by the language and carried out by the structure-value kind. It confirms the review of 2026-12-07. Two parts also work as conditions: 'by relative path' is R05 (b), and 'nothing derived' keeps the value's content to what was decided, so that readers are not disturbed by, and the value does not wait on, everything computed from it (cost).
- **What it is for:** Says what a structure value consists of: its type, its parameters and the values decided inside it, each named relative to it. It carries nothing computed from those and nothing about where it sits.
- **A breach:** A structure-value kind puts the mass computed from a plate's dimensions into the plate's value. Passing the plate as an argument now waits for the mass, and every reader of the plate runs again when the density changes.
- **Check:** not surveyed. The two-places test covers the relative-path part for the kinds in its table. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** The ruled definition of a structure value; what it requires beyond that is already O3 and O7, so not a separate obligation.

#### R31. a kind that declares children

A declaration a kind builds holds no path, no definition name and no source text in its recipe, binds no input to a path, and a ref never goes up or is absolute.

> Line 71: “It contains no path, no name of a definition and no source text.”
> Line 72: “No input is attached to a path.”
> Line 74: “A node's source (an expression, a constraint body, an operation list) is not in the recipe.”
> Line 149: “A ref never goes up and is never an absolute path.”

- **Mark:** **c** cannot break silently (cannot be written); also b
- **Why that mark:** Held by the shape of the types, for every kind. The recipe is built by the core from the kind's ID and VERSION alone (recipe.rs). A binding is an input key, steps down from the declarer, one of the declarer's own refs, or a constant (declaration.rs::Binding). A ref is a binding name and steps down (reference.rs), and a step has no 'up' (step.rs). An author cannot write a breach: c. What it protects is b: a key that holds no place, so that a result can be found at any place. An author can still put a name or source text into a constant; that enters the child's key by its content and costs sharing, not an answer.
- **What it is for:** What a parent says about a child never names a place outright: only 'this input', 'this far below me', 'what I was given', or a constant. So the same description of a child means the same computation anywhere.
- **A breach:** None can be written: there is no way to build a declaration bound to an absolute path, or a ref that goes up.
- **Check:** The types Recipe, Binding, Ref and Step. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/declaration.rs::Binding; crates/reify-eval-core/src/reference.rs::Ref
- **Doubt:** One gap: a kind's ID is a text its author chooses and could hold a definition's name.
- **Note for review:** Not a requirement on an author: the types leave no way to break it. It describes the interface.

#### R32. every kind

The kept-code list of section 5.4 (eight bullets): things kept code does that break "a result must not contain where it is", each "work for a node-kind design, not for the core".

> Line 324: “a closure value hashes the absolute ids of what it captured”

- **Also relied on at lines:** 325, 326, 327, 328, 329, 330, 331
- **Mark:** **none**
- **Why that mark:** A dated list of what kept code does, not a requirement. Line 11 says statements about the engine as built 'are provenance, not maintained claims', and line 321 calls each 'work for a node-kind design, not for the core'. Every bullet is a breach of an entry already listed: absolute ids, cell ids and path strings (R05, R27a: b); names of definitions (R29b: b or cost); kernel handle numbers (R06: a), with a content that leaves them out while FEA reads them (R14: b); a byte position (R27b: a); names of faces kept in one table per build (R01a's 'engine-level table', and U3). The primary mark is that of most bullets.
- **What it is for:** A work list: eight things the old code does that the kinds built on the core must not do. Each is a case of a rule stated elsewhere.
- **A breach:** See the entries it points to. For example line 329: `self.children` evaluates to a list of path strings (R05).
- **Check:** not surveyed as an entry; the checks are those of R05, R06, R14, R27 and R29. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/two_places.rs::the_two_places_test_holds_for_every_toy_kind
- **Not a separate requirement:** Adds no requirement: every bullet is a known breach of R05, R06, R14, R27 or R29, recorded as provenance (line 11).
- **Note for review:** Not a requirement: a dated work list. It could leave the list of requirements.

#### R33. every kind

Heavy synchronous work runs in a section on a resource's thread and is waited for, not on the executor thread.

> Line 511: “**Heavy synchronous work runs elsewhere and is waited for.**”

- **Also relied on at lines:** 510
- **What the text says the core does:** A section given to cx.exclusive runs on the resource's thread; the executor thread stays free.
- **Mark:** **d** resources. Not a separate requirement
- **Why that mark:** Latency and threads: one thread runs every body (line 507), so a body that computes for long on it holds up every other body and the host's turn. No answer changes: d. As worded it describes the scheduler, and for a kernel it is already forced, since a kernel can be reached only inside a section (R07b). What is left to an author is heavy work that needs no resource; there the text requires nothing and nothing checks.
- **What it is for:** Long computations go into a section on a worker thread, and the body waits for them, so that the one thread that runs all bodies stays free for the others.
- **A breach:** A kind sorts ten million numbers in its body and not in a section. Every other body, and the slider the user is dragging, waits until it has finished. All answers are the same.
- **Check:** not surveyed. Only a measurement of how long one body holds the executor thread would show it. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** Describes the scheduler. For a kernel the interface forces it (R07b); for other heavy work the text requires nothing and nothing checks.
- **Note for review:** Not worded as a requirement, and no answer rests on it; if it is meant to bind, it is a latency rule with no check.

#### R34. a kind that evaluates expressions

A graph failure is not a language value and an expression cannot catch it.

> Line 494: “A graph failure is not a language value and an expression cannot catch it, as the original design requires.”

- **Mark:** **layer**
- **Why that mark:** A rule of the language ('as the original design requires'): an expression cannot test for a failed read or recover from one; the cell that read it is blocked. A kind that let an expression catch one would still give answers fixed by what was read, so the core needs nothing here: not a, not b. Owner: the language; the expression evaluator's adapter carries it out. It is R24 for expression cells, with 'cannot' where R24 has 'normally'.
- **What it is for:** A failure in the graph (a kernel error, a cycle) is not a value an expression can test for. A cell that reads one is blocked; it cannot fall back to something else.
- **A breach:** `let z = if determined(self.a.out) then 1 else 2`, where a.out is on a cycle: z must answer 'blocked', not 2 (corpus entry cycle-through-and-operand-cannot-be-caught). An adapter that handed the failure to `determined` as 'not determined' would answer 2.
- **Check:** The adapter's corpus, for the cases written there. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus/evaluator-reads/cycle-through-and-operand-cannot-be-caught.toml
- **Doubt:** The adapter's module text (adapter/rounds.rs) says one failure is turned into a value by its reader: a member whose presence is undetermined reads as undefined (its 'D13 item 11'). Not checked whether that was ruled as an exception to this sentence.
- **Note for review:** A rule of the language that the adapter carries out, not for the core's list. The built adapter departs from it in one case: its module text says a member whose presence is undetermined is 'the one failure a reader turns into a value' (instance plan, decision D13 item 11). Whether that exception was ruled was not checked.

#### R35. a kind that reports progress or publishes partial results

Progress goes only through cx.progress and nothing an answer depends on rides on it; a partial result is published only while the body is still working.

> Line 506: “**Progress** (an iteration count, a residual) goes through `cx.progress` to every live request whose demand needs that path, and is kept nowhere.”
> Line 501: “**intermediate**: the body published a partial result and is still working”

- **What the text says the core does:** An answer computed from an intermediate input is shown and marked intermediate; only final answers are stored; readers are answered again when the input becomes final.; Sent to every live request whose demand needs that path; kept nowhere.
- **Mark:** **none**
- **Why that mark:** Describes two calls of the interface, neither built on Cx (a section has progress; nothing has emit). Nothing a body could do with them changes an answer, and that is the core's doing: progress is 'never recorded or stored' (line 143) and no body can read it, and a partial result is never stored and 'never made final by comparison' (line 501). The one thing it asks of a kind, that an iteration count or a residual goes out as progress and not in the result, is R26. So it is the core's own interface (sections 2.3 and 9) and not a condition on kinds: meaning, owned by the core.
- **What it is for:** Running commentary (iteration counts, residuals) goes to whoever is watching and is then thrown away; a half-finished result may be shown while the body still works. Neither is ever kept or read by another node.
- **A breach:** None that changes an answer. A kind that put its residual into its result instead would be breaking R26.
- **Check:** not surveyed; there is nothing to check while the calls do not exist. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** Binds nobody: the calls are not built, and the one thing in it that could bind (keep such things out of the result) is R26.
- **Note for review:** Not a requirement on a kind; it describes two calls that do not exist yet.

#### R75. the author of a reading kind (with the author of the kind it reads)

A read names the type it expects, and that is the type the kind at the place read gives.

> Line 151: “A read names the type it expects; if the answer is a value of another type, the reader is given a failure that names both.”

- **Mark:** **c** cannot break silently (error in the design (ruling 2.3))
- **Changed after the critic:** Row added after the critic's review.
- **What it is for:** Two kinds written apart agree on the type that passes between them. Where they do not, the reader is given a failure naming both types and never a value of the wrong type.
- **A breach:** A kind reads its scope's `width` as a length where the cell kind gives a count: the reader is given the failure naming both types.
- **Check:** The core's failure (failure.rs, Failure::WrongType). Built: yes. Reaches kinds outside the core crate: yes.
- **Note for review:** Added by the critic: it is the third of the three 'errors in the design' of ruling 2.3 of the sort record (the other two are R45a and R51) and was in no row.


### Chunk C. Kinds whose results are not deterministic or that use what was there last time

#### R36. a kind that uses previous

A body that used previous returns a result that is not deterministic.

> Line 363: “A body that used `previous` returns a result that is not deterministic.”
> Line 347: “and never when the body used `previous`”

- **What the text says the core does:** If its value is not hashed by value, it carries a nonce (5.2).; The result is treated as not deterministic.
- **Mark:** **none**
- **Why that mark:** A special case of O8 (R16). G0 lets an answer depend on history only through a result marked not deterministic, and hands the fresh evaluation exactly those results; a result that started from last time's answer and is claimed deterministic makes a session's answer differ from the fresh one with nothing to account for it. The plain interpreter has no last time, so the breach shows as a session answer that differs from the plain interpreter's, not inside it.
- **Changed after the critic:** Line 344 gives this to the core: 'A result is treated as not deterministic unless its body claims otherwise, and never when the body used `previous`.' A use of previous is a call the core sees, so nothing is asked of an author. The text added on 2026-12-13 confirms it: 'A body used `previous` when `previous` gave it a result or "what changed" answered it', which the core knows.
- **What it is for:** If built: a result worked out from what the same place answered last time can differ from one worked out from nothing, so it must be marked as one that may vary. Unmarked, it is stored and shared as if it were the one possible answer, and a newly started core disagrees with the session.
- **A breach:** A mesh-smoothing kind starts from the vertex positions it kept last time and says its result is deterministic. After two edits its mesh differs in the last digits from the mesh a newly started core computes for the same snapshot; the core has stored it with no mark, every identical part shares it, and a comparison of the session with a fresh evaluation is not handed it and reports a difference.
- **Check:** None today. Once previous is a call on cx the core can see that a body used it and file the result as not deterministic itself, as it already does for a view-opener whose trials took such a result. Built: no. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks: crates/reify-eval-core/src/cx.rs has no previous and no keep)
- **Doubt:** Line 344 ('treated as not deterministic ... and never when the body used `previous`') reads as the core's own doing; if the core forces the class when previous is built, nothing is asked of the author.
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today. Before that; it is a special case of O8, and if the core forces it when previous is built it is not a requirement on an author at all.

#### R37. a kind that uses previous

What a body was given from last time may change which acceptable result it returns, never its class.

> Line 353: “What a body was given from last time may change which acceptable result it returns, never its class.”

- **Mark:** **a** answer
- **Why that mark:** G0's second sentence pins a result that is not deterministic to its kind's tolerance of one computed cold; a value against a failure, or 'determined' against 'not uniquely determined', is not a matter of tolerance. A breach makes the class of an answer depend on earlier sessions, which G0 does not allow. Nothing has to be stored or shared for the session's answer to differ in class from the cold one, so it is not b.
- **Changed after the critic:** Marked a on the ground of G0's second sentence (line 526): the class and tolerance of a result that is not deterministic are part of what a right answer is. The marking seat's sentence 'Nothing has to be stored or shared' was wrong of what was there last time, which is kept state.
- **What it is for:** If built: what a place answered last time may help a body get to its answer sooner and may shift the answer within what the kind calls close enough. It must never decide whether the body succeeds or fails, or else the same design passes in one session and fails in another.
- **A breach:** The contract's own probe of the kept dimensional solver: the same problem gave 8, gave 2, or failed as 'not uniquely determined', depending only on the geometry it started from. On the core: the user drags a part and drags it back, the snapshot is the one it began with, and the solve now answers 'not uniquely determined' where a newly started core answers 8.
- **Check:** Per kind: solve the same snapshot cold and warm and compare the class of the two results (the text's own check, line 350). Since 2026-12-13 the core crate has tests over a toy warm kind (tests/eval_core/previous.rs, previous_questions.rs); they were not surveyed row by row. Built: partly. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks items 18 and 20: no cold and warm test, no previous)
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today.; when built it changes answers and is in none of O1 to O10 (O8 covers only the claim), so with R39 and R41a it is a candidate for the list of obligations.

#### R38. a solve kind

Whether a solve succeeded, and whether a strict unknown was judged uniquely determined, is computed from points derived from what the body read before opening any view.

> Line 353: “Whether a solve succeeded, and whether a strict unknown was judged uniquely determined, must be computed from points derived from what the body read before opening any view.”

- **Also relied on at lines:** 478
- **Mark:** **a** answer
- **Why that mark:** It is R37 for a solve's two verdicts. Exactly: the plain interpreter always solves cold, so its own answer is not at stake from a warm start; what is at stake is G0's second sentence, that the session's solve result is within its kind's tolerance of one computed cold, and 'succeeded' or 'uniquely determined' is a class, not something a tolerance covers. G0 lets the solved values vary within tolerance and does not let these two verdicts vary.
- **What it is for:** If built: a solve may start its search from last time's answer to save work, but whether it reports success, and whether it reports that a strict unknown has exactly one value, must come out the same as if it had started from nothing. Otherwise a design is solved in one session and reported unsolvable in the next.
- **A breach:** A solve judges 'this strict unknown has one value' by searching from last time's answer only: started there it finds one solution and reports the unknown determined; a newly started core, searching from points worked out from the constraints, finds two and reports 'not uniquely determined'. (The kept dimensional solver did this: 8, 2 or a failure from one problem, line 350.)
- **Check:** Per kind: 'by solving cold and warm' (line 350) and comparing the two verdicts. Built: no. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks)
- **Doubt:** What 'points derived from what the body read before opening any view' rules out besides last time's answer is not clear: a start derived from a read through a view is also a function of the snapshot. The solve plan's wording is 'points derived from the problem' (line 475).
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today. The one solve built is the test solver; it is the solve's case of R37, is in none of O1 to O10, and its check ('tested per kind, by solving cold and warm') is not built.

#### R39. a kind that uses previous

A body gives an acceptable result with or without what it was given from last time.

> Line 364: “a body must give an acceptable result with or without it”

- **Mark:** **a** answer
- **Why that mark:** The plain interpreter is always 'without it': a kind that needs last time's answer to give an acceptable one gives the plain interpreter an unacceptable answer or a failure. It is also what makes G0's 'one computed cold' exist at all. What was there last time can be missing in any session (a first run, a trimmed result, another process), so no storing or sharing is needed to show the breach.
- **What it is for:** If built: a body must be able to work out a good answer from nothing, because what the place answered last time is often not there. A kind that only knows how to refine an old answer fails, or answers badly, the first time a design is opened.
- **A breach:** An FEA kind refines last time's solution vector and has no way to start from nothing: on a newly started core, or after the store dropped the old result, it is given nothing and returns a failure (or a field of zeros) for a design that has a good answer.
- **Check:** Per kind: evaluate on a fresh core (cold) and compare with a session that has history, within the kind's tolerance. Since 2026-12-13 the core crate has tests over a toy warm kind (tests/eval_core/previous.rs, previous_questions.rs); they were not surveyed row by row. Built: partly. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks items 20 and 27)
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today.; it changes answers and is in none of O1 to O10.

#### R40. a kind that uses previous

A body may return the last final result at its path only when the new one is within its tolerance, measured against a result computed cold from what this run read.

> Line 355: “A body may return the last final result at its path when the new one is within its tolerance.”

- **Mark:** **a** answer. Not a separate requirement (see R41)
- **Why that mark:** A permission with a condition, and the condition is R41a applied to one move. An old result returned when the new one is outside the tolerance is an answer that depends on history further than G0's second sentence allows. Where the condition holds no answer is lost and the readers are spared a re-run.
- **Changed after the critic:** The contract gained two sentences here on 2026-12-13 after the list was first taken; the row now follows them. The critic's doubt (an old result within tolerance of a new warm one could be two tolerances from a cold one) is what Leo's ruling settled.
- **What it is for:** If built: a body may hand back the result its place had last time, so that nothing that read it has to run again, but only when the freshly computed result is close enough to it. Handed back when it is not close, the old result is a stale answer that every reader keeps.
- **A breach:** An FEA kind with a tolerance of 1% returns last time's result whenever an edit 'looks small', without computing how far the new field is from the old. A load doubled in one edit still shows the old stress, and no reader runs again because the content did not change.
- **Check:** Per kind, a chain of edits each smaller than the tolerance; the core crate has it for its toy warm kind. A sampled debug-mode check is task #11889. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/previous_questions.rs::warm_answers_stay_within_tolerance_of_cold_along_a_chain_of_small_edits
- **Not a separate requirement:** A special case of R41a.
- **Note for review:** Leo ruled this on 2026-12-13 (esc-10572-4, 'Kind's duty + check'): the bound is the kind's duty, measured against a cold result, and tested per kind by a chain of edits each smaller than the tolerance. The contract now says so at this line. The debug-mode check that samples it is task #11889, not built. No kind can yet state its tolerance to the core (see R41a).

#### R41a. a kind whose results are not deterministic

Each result that is not deterministic is within its kind's tolerance of one computed cold; any result the body returns for a key is acceptable for that key.

> Line 529: “Separately, each such result is within its kind's tolerance of one computed cold.”

- **Mark:** **a** answer
- **Why that mark:** Line 526. This sentence is half of G0 itself. A result that is not deterministic varies even in the plain interpreter, from one run to the next, and this tolerance is the only bound on how far; without it 'the answer' at such a place has no definition. Storing and sharing are not involved.
- **What it is for:** A kind whose results may vary from run to run must keep every one of them within a stated distance of what a run from nothing gives. Without that bound, two cores can show different numbers for one design and nothing says which is wrong.
- **A breach:** A meshing kind that says its results may vary gives 1,204 elements on one run and 87 on another for the same inputs. A mass computed from whichever mesh was stored first is 3% away from what a newly started core shows, and nothing can call either wrong, because the kind never said what 'close enough' is.
- **Check:** Per kind: compute cold more than once (and warm, once previous exists) and compare within the kind's stated tolerance. Built: no. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks; crates/reify-eval-core/tests/eval_core/determinism.rs has only a stand-in of its own, NearlySeventy)
- **Note for review:** No place exists where a kind states its tolerance (the Kind interface has no such item, though ruling 2.2 of 2026-12-07 says each kind states what 'acceptable' means against a cold computation), and the core compares nothing with a cold result, so this half of G0 can be neither stated nor checked per kind today; it will bind the first kind whose results are not claimed deterministic (none outside the core's toy kinds yet) and is in none of O1 to O10.

#### R41b. a kind whose results are not deterministic

Each result that is not deterministic is within its kind's tolerance of one computed cold; any result the body returns for a key is acceptable for that key.

> Line 349: “any result the body returns for a key is acceptable for that key”

- **Mark:** **none**
- **Why that mark:** Line 346. It says what the core takes as the answer at a key whose result is not deterministic: whichever result the body returned. It asks nothing of the author; the bound on what a body may return is R41a. Owner: this contract, section 5.6.
- **What it is for:** It tells the reader that the core does not choose between two results for one key by quality: the first one filed stands.
- **A breach:** None: the sentence asks nothing of a kind's author, so an author cannot break it.
- **Check:** Not surveyed; nothing to check of a kind. The core's side (a second run at a filled key answers the result already held) is a test of the core. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** It states the core's stance, not a condition on a kind; the requirement it could be read as is R41a.
- **Note for review:** Not a requirement on a kind's author.

#### R42a. a kind that uses keep

State kept beside a result is immutable and is not part of the result's content.

> Line 362: “It is immutable”

- **Also relied on at lines:** 141
- **Mark:** **b** store
- **Why that mark:** Line 359. State kept beside a result exists only in an engine that keeps what was there last time; the plain interpreter has none. State changed after it was kept reaches a later run at the same place, or a run in another live snapshot, as a different 'last time' from the one the core recorded: two runs would affect each other outside the core. It is O6 (does not change what it read) for kept state.
- **What it is for:** If built: what a body keeps for next time must not be changed afterwards by anyone, so that every later run is handed exactly what was kept.
- **A breach:** A solver keeps its last point in a buffer it can still write to, and a later run of the same place refines the point in the buffer. A second live snapshot evaluating the same place is handed the half-written point as 'last time'.
- **Check:** Not surveyed (cx.keep is not built). The type the core asks of kept state would be the check: handed back shared and not writable. Built: no. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks items 4 and 20)
- **Doubt:** Whether this is a duty of the author or a property the interface will force cannot be told before cx.keep exists.
- **Note for review:** Built since the list was first taken: `cx.previous`, `cx.keep` and `cx.changed` landed with task #10572 on 2026-12-13. No kind in the instance crate uses them yet, so the row binds only the core crate's toy warm kind today.; when built it is O6 (R12, R13) applied to kept state, a special case and not a new obligation.

#### R42b. a kind that uses keep

State kept beside a result is immutable and is not part of the result's content.

> Line 362: “is not part of the result's content”

- **Also relied on at lines:** 141
- **Mark:** **none**
- **Why that mark:** Line 359. It describes what the core does with kept state: it enters no content and no key. `content` is given only the result, so an author has no way to break it. It concerns only the engine that stores, hence b, but nothing is required.
- **What it is for:** It tells the author that keeping state for next time does not disturb the readers of the result.
- **A breach:** None: an author cannot put kept state into a content; `content` sees only the result.
- **Check:** Not surveyed (cx.keep is not built); nothing to check of a kind. Built: no. Reaches kinds outside the core crate: no. Evidence: none (the survey of checks items 4 and 20)
- **Not a separate requirement:** A description of the interface. What an author could do wrong with kept state is covered by R37 and R39.
- **Note for review:** Not a requirement on a kind's author.

#### R43. a solve kind

A solve may claim to be deterministic only if its outcome is deterministic given that its non-deterministic inputs conform to their declared tolerances (Leo's words, 2026-12-09).

> Line 352: “A solve may only claim to be deterministic if its outcome is deterministic given that the non-deterministic inputs conform to their declared tolerances.”

- **Mark:** **a** answer. Not a separate requirement (see R16)
- **Why that mark:** A special case of O8 (R16), for a solve whose trials took a result that is not deterministic. As built the question does not arise: the core files such a view-opener as not deterministic whatever its body claims, so its result is handed to the fresh evaluation and G0's first sentence holds without the author doing anything; its values are then bound only by G0's second sentence (R41a) and the class rule (R37, R38). Leo's sentence is the condition for an exception to that default. If a way to claim the exception is built, a false claim makes an answer depend on which acceptable input a trial happened to see.
- **What it is for:** If a way to say so is built: a solve whose trials read something that may vary could still say its own result never varies, but only if that is true for every input within the stated tolerance. Said falsely, the solve's result is stored and shared as the one possible answer while another run would have decided otherwise.
- **A breach:** If the claim could be made: a solve picks the smallest whole number of ribs whose stress, from an FEA whose results may vary, is under a limit, and says its result is deterministic. The stress varies in the fourth digit and sits on the limit, so one run picks 5 ribs and another 6; the stored 5 is shared by every identical design and a newly started core answers 6. Today the core ignores the solve's claim in this case, so it cannot happen.
- **Check:** The default is enforced by the core for every kind: such a view-opener's result is filed as not deterministic. For the exception: none; no kind can make the claim stick and no tolerance is declared anywhere. Built: partly. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/finish.rs::filed; crates/reify-eval-core/tests/eval_core/determinism.rs::a_view_opener_whose_trial_computed_a_nondeterministic_result_is_not_deterministic
- **Not a separate requirement:** A special case of O8 (R16); as built, the core overrides the claim.
- **Doubt:** The sentence uses 'deterministic' more loosely (given inputs within tolerance) than the Words list and 5.6 (a function of its key, bit for bit); the build kept the strict sense. The sentence says 'a solve'; the rule built says 'a view-opener'.
- **Note for review:** As built this sentence binds nobody: the core overrides a solve's claim, a solver has no way to say it meets the tighter rule, and no tolerance is declared anywhere (all left to the solve design); it would be a special case of O8, and its sense of 'deterministic' is not the contract's bit-for-bit one.

#### R44. a solve kind and the kind of a solved thing

There is no "keep the previous value" as state: an unknown a solve does not decide is not answered with its old value.

> Line 459: “There is no "keep the previous value" as state, because an answer cannot depend on history.”

- **What the text says the core does:** The previous value can still be shown, marked pending (a display, not an answer).
- **Mark:** **a** answer. Not a separate requirement (see R37)
- **Why that mark:** The text derives it itself: 'because an answer cannot depend on history'. Today the only way to keep an old value is a channel outside cx, which O1 (R01) forbids; once previous is built, answering an undecided unknown with its old value changes the class of the answer (a value where the cold answer is undefined with a reason), which R37 forbids. The plain interpreter would show a value that comes from an earlier session and not from the snapshot.
- **What it is for:** A solve that finds nothing for an unknown must not leave the unknown at the value it had before the edit, or the design shown depends on what the user did earlier and not on the file.
- **A breach:** A solved-part kind remembers its last value in a table of its own. The user tightens a constraint so that the solve finds nothing; the part still answers 12 mm in this session, and reloading the same file answers undefined with the solve's reason.
- **Check:** A session compared with a fresh evaluation after each edit shows a value kept from before the edit. Built for the catalogue entries of the instance kinds, with the test solver. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/edit_sequence.rs (the survey of checks)
- **Not a separate requirement:** A consequence the text itself draws from G0; it is O1 today and R37 once previous is built, and what an undecided unknown answers instead is R63.
- **Note for review:** Not a separate requirement: a consequence of G0, covered by O1 today and by R37 once previous is built; it sits in group C but belongs with the solve's meaning (R63).


### Chunk D. Kinds that open a view

#### R45a. a kind that opens a view; the kinds that make supposable places

Anything a view may substitute must have exactly one path. A structure value that has flowed from where it was made has none.

> Line 373: “So anything a view may substitute must have exactly one path.”

- **Also relied on at lines:** 457
- **Mark:** **c** cannot break silently (error in the design (ruling 2.3))
- **Why that mark:** Line 370, the opener's half. A body names what it supposes by ref, and a ref can name only a node's place, an input, a constant or nothing. The core refuses every wrong case an opener can produce: a ref that names no node's place, and a place named twice in one substitution, end the opener's run with the failure 'not supposable' naming the ref (c). The failure comes when the first read goes through the view, not when the view is made. Ruling 2.3 of 2026-12-07 does not count this among the two refusals: it calls 'a view supposing something with no place of its own' an error in the design that stays meaning (meaning).
- **What it is for:** A view changes the value at a place, so what it is told to change must be one place. A solve that names something that is not a place gets a named failure and no wrong answer.
- **A breach:** A solve names, as one of its unknowns, a snapshot input, or a constant of its declaration, or the same place twice. When its first read goes through the view, its run ends with the failure 'not supposable' naming that ref.
- **Check:** The core refuses, for every kind. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/failure.rs::Failure::NotSupposable; crates/reify-eval-core/src/serve/view_read.rs::open; crates/reify-eval-core/tests/eval_core/views.rs::a_substitution_naming_no_place_of_its_own_fails_the_run
- **Note for review:** The opener's half is enforced by a named failure for every kind, so it needs no obligation; note that by ruling 2.3 this failure is an error in the design, not a refusal, and the sentence task 10735 was to bring Leo for it is not in the text.

#### R45b. a kind that opens a view; the kinds that make supposable places

Anything a view may substitute must have exactly one path. A structure value that has flowed from where it was made has none.

> Line 373: “Every sub, every element of a collection, and every node a body declares has one. A structure value that has flowed from where it was made has none”

- **Also relied on at lines:** 457
- **Mark:** **layer**
- **Why that mark:** Line 370, the half the core does not refuse and cannot: a thing that lives at two places, or at none, cannot be named by one ref, so the core never sees the case. It tells the kinds that make what a solve may choose (instances, collections, structure values) that each such thing is one node at one place. Under a breach the core still answers by its rule: the supposed place holds the trial value and every other place is as it was. That is a defined answer and not the trial the author meant. Owner: the instance design (docs/prds/instances-on-the-core.md) and the solve design (Example 11; line 454, 'An unknown is any node with one path').
- **What it is for:** A thing a solve is to choose must exist at exactly one place. If the same thing can be reached at two places, a trial changes it at one and leaves it at the other, and the solve judges a design in which one thing has two values.
- **A breach:** A collection kind gives each element two steps, [2] and {'m6'}, both full nodes. A solve owns the diameter at [2], and a constraint is written through the key. Under the trial the value tried at [2] is not seen at {'m6'}: the constraint is judged against a bolt with two diameters, or the read there reaches the solve again and the solve answers 'cycle'.
- **Check:** Not surveyed. None is possible in the core; it is a rule for the layer that decides what may be written `auto`. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** Another layer's meaning (what may be an unknown: the instance and solve designs), not something the core needs of a kind; R53 is its case for collections.

#### R46. a solve kind by the requirement sentence; every kind that opens a view by the sentences around it

A solve supposes only the places that take its answer (older wording, still present nearby: a view supposes only places that read its opener). A what-if on any other place is asked of an edited snapshot, not of a view.

> Line 383: “A solve supposes only the places that take its answer.”
> Line 383: “A view that supposes a place that does not read its opener breaks that requirement”

- **Also relied on at lines:** 370
- **What the text says the core does:** 'This is a requirement on kinds, which the core does not check'; on a breach 'the rule above still gives every answer under it': an opener that took in nothing of the trial answers as in the surrounding state (2 where the edited state gives 5); 'and the rule above still gives every answer under it: a view-opener that took in nothing of the trial answers as in the surrounding state even where its own trials read that place.'; example n := 5 answers 2 where the state with n = 5 gives 5
- **Mark:** **promise**: a trial is the truth about the supposed design
- **Why that mark:** What is required, of whom: by the requirement sentence, of a solve, that it suppose only places that take its answer; by the sentence after it, of any view, that it suppose only places that read its opener. The core checks neither. Under a breach it answers by the same rule as always: a view-opener met under the view that took in nothing of the trial before its own first view answers as in the surrounding state, even where its own trials read the supposed place (2, where the state with n = 5 gives 5). That answer is defined, and is the same on a fresh core and in any order of asking, so G0 is not at stake and the mark is not a. What is at stake is whether a view is 'the state as it would be if `with` held' (line 127; line 367 says it at length): that is true only of a view that keeps the requirement. Owner: section 6 of this contract (what a view means) and, for solves, the solve design.
- **Changed after the critic:** Marked 'meaning' by the marking seat, on the ground that the answer under a breach is defined and the same on a fresh core. The critic: it is not another layer's business. Lines 127 and 367 say what a view is, and line 380 makes that true only under this requirement; the text calls it 'a requirement on kinds, which the core does not check', and Leo ruled 'Leave the requirement as a duty on kinds.' The crate's trial-truth test grades a wrong trial answer a defect of the engine where the view keeps the requirement and 'not its own rule' where it does not. So it is the premise of a promise of the core, the truth of a trial, and a breach gives no failure and no report.
- **What it is for:** It is the condition under which a trial shows the design as it would really be with the tried values. A kind that supposes a value at a place that does not take its answer can be shown, with no failure and no report, a picture that matches no state of the design, and decide on it.
- **A breach:** The text's case: a kind opens a view supposing n := 5 at a plain cell n whose value is 2 (n does not read that kind). Through the view it reads k, which an inner solve decides; the inner solve reads n only through its own view and chooses the smallest k at least n. The core answers 2 for k under the view, where a snapshot edited to n = 5 gives 5. Nothing fails and nothing is reported.
- **Check:** None: 'a requirement on kinds, which the core does not check'. One test pins what the core answers under a breach, and the trial-truth walks grade the answers of a breaching view as 'not the engine's own rule', with no claim about what is right. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/nested_views.rs::a_view_opener_that_took_in_nothing_of_the_outer_trial_answers_as_in_the_surrounding_state; crates/reify-eval-core/tests/eval_core/trial_truth/mismatch.rs::Grade::NotItsOwnRule
- **Doubt:** If 'wrong' in the test for a includes 'not the state line 367 defines', this is a: the plain what-if (an edited snapshot) gives 5 and the rule gives 2. I followed the text ('the rule above still gives every answer under it') and the ruling of 2026-12-08 (what was called a limit 'is the edge of the rule').
- **Note for review:** Two things: the bullet names two subjects (a solve; any view) and two objects (places that take its answer; places that read its opener), so a view opened by a kind that is not a solve, and a place that reads the solve without taking its answer, are each bound by one sentence and not by the other; and this duty, which Leo ruled stays on kinds and unchecked, is in none of O1 to O10 although a kind that breaks it gets no failure and a what-if that is not one, so line 104 ('the whole of what makes a kind safe to add') is true of it only if 'safe' means G0 alone.

#### R47. the kind of a solved thing (instance kinds)

Each solved thing is a node that reads the solve and takes its part.

> Line 457: “Each solved thing is a node that reads the solve and takes its part.”

- **Also relied on at lines:** 383
- **Mark:** **promise**: a trial is the truth about the supposed design
- **Why that mark:** The place's half of R46: for a solve to suppose only places that take its answer, each solved thing must be a node that reads the solve and answers its part of it, unchanged. The core needs nothing of it for G0; a part that did otherwise still gets defined answers. What depends on it is that the real design, once the solve has decided, is the design its accepted trial saw, and that two solves that need each other meet as a ring (line 380: 'each unknown is a place that reads its opener, as a solved part reads its solve'). Owner: the solve design and the instance plan (the unknown kind).
- **Changed after the critic:** The place's half of R46; line 380 also rests ring detection on it.
- **What it is for:** The value a solve decides reaches the design only because the solved thing reads the solve and takes its part. A solved thing that got its value some other way would leave the real design different from the one the solve tried and accepted.
- **A breach:** A solved-part kind answers its default, 10 mm, and never reads the solve. The solve tries 4 mm, finds every constraint satisfied under that trial and decides 4 mm; in the real design the part is still 10 mm and the constraints the solve satisfied are violated.
- **Check:** Not surveyed. For toy solves the core's trial-truth walks compare the real design with the accepted trial (checks K7 to K9). The real unknown kind reads its decision below its instance's solve by construction. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/trial_truth/mismatch.rs (Check::K8, Check::K9); crates/reify-eval-instances/src/unknown.rs
- **Note for review:** Stated as a fact about solved things; it is the other half of R46 and is best reviewed with R46 and R48 as one requirement: the place reads the solve, takes its part, with exactly the content the solve supposed.

#### R48. a solve kind

A solve substitutes outcomes with exactly the content its result will give.

> Line 374: “provided the solve substitutes outcomes with exactly the content its result will give”

- **Mark:** **cost**: a trial is the truth about the supposed design (the value half); also promise
- **Why that mark:** As the text states it, the clause is the condition for a reuse: where the content supposed differs from the content the result's part gives, nothing computed under the last trial is found in the real design, and it is computed again with the same answers (cost). Where the two differ in value and not only in content, the real design is not the design the accepted trial saw: the solve reports a decision it never tried. That is the solve failing its own meaning, with every answer still a function of the snapshot (meaning; owner: the solve design). A wrong answer through the store needs the opposite case, two different values given one content, which keeps this clause to the letter and breaks O7 or U2 (the searching seat's candidate 2); that case is theirs and not this entry's.
- **What it is for:** So that what the last trial worked out is found again once the solve has decided, with nothing copied, and so that the design the solve accepted is the design that results.
- **A breach:** The core's test: a toy solve supposes each value with a content made from the value alone, where the solved node's result has another content. After it decides 3, the node that reads the unknown runs once more in the real design, though the last trial had computed the same thing. With a difference in value: a solve supposes a part of another type than the place gives, and the part answers a failure in the real design that no trial saw.
- **Check:** A count of bodies run in the real design after the solve decides (none more when kept), for one toy solve; the trial-truth walks leave out the breaching outcomes on purpose, as 'the kind breaking the rule ... not the core'. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/rested_on.rs::final_state_finds_trial_results_when_solver_substitutes_final_content; crates/reify-eval-core/tests/eval_core/trial_truth/template.rs::KindOfFamily::outcomes
- **Doubt:** Whether 'exactly the content' is meant to cover the value too is not said. U2's last sentence (the supposed outcome is of the type the place's readers expect) overlaps this entry.
- **Note for review:** Stated only as a proviso ('provided the solve ...'); a breach costs work or, where the value differs, leaves a decision that was never tried, and never a wrong answer through the store; review it with R46 and R47 as one requirement on solves.

#### R49. unclear: the core, or a solve kind that solves loops

Where a loop between view-openers is answered with values and not "cycle", they are the only set that fits.

> Line 383: “Where values are answered instead, they are the only set that fits: a set fits when each one's answer is what its own trials give with the others' answers held.”

- **What the text says the core does:** the core may instead answer each with the failure 'cycle', described the same whichever was asked first
- **Mark:** **a** answer
- **Why that mark:** If values are answered on a loop and more than one set fits, which set is answered depends on which solve was asked first: an answer that depends on the order of demands, in the plain interpreter too. The text says so ('Without this the answer would depend on the order'). 'The only set that fits' removes it. As built nothing answers values on a loop: the core answers a failure at each place, the same in either order.
- **What it is for:** Where two solves each need the other's answer, values may be answered only when exactly one set of values fits. Otherwise the design would show one set or another depending on what the user looked at first.
- **A breach:** If loop solving were built: solves A and B each need the other's unknown, and both (1, 2) and (3, 4) fit. A loop solver that answers the first set its search reaches gives x = 1 when A is asked first and x = 3 when B is. Today the core answers a failure at both, in either order.
- **Check:** That the core fails a loop the same way in either order is pinned by a test. For values: none; Part C says the meaning-level check compares only that an answer failed. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/nested_views.rs::mutually_dependent_solves_fail_as_one_cycle_whatever_the_demand_order
- **Doubt:** Who is bound is not said. The sentence before it has the core as its subject ('The core may answer each with the failure'); a kind cannot see a ring, which the core finds on its own waits; Part C leaves 'who builds loop solving' and 'what happens when several sets fit' to the solve design.
- **Note for review:** Who is bound is unclear (the core, or a solve kind that solves loops, which nobody has built); it binds no kind today, and if loop solving is ever given to a kind this is an answer-changing requirement outside O1 to O10. Line 471 has the same unsettled subject: 'A missed coupling that an evaluation meets is never answered wrongly: it is resolved to the only set that fits, or reported.'


### Chunk E. Kinds that declare children or control structure

#### R50. a kind whose result declares children

The children a result declares are part of the result, so its content covers them: two identical instances declare the same children.

> Line 391: “It is part of the declaring node's result, so it is content: two identical instances declare the same children.”

- **Mark:** **b** store
- **Why that mark:** A special case of O7 (R14): what `declares` and `steps` answer from a result is something a reader of the result can see, so `content` must cover it. The plain interpreter never uses a content, so a breach shows only where the core decides by content whether to look again: after an edit, a result whose children changed and whose content did not is taken as unchanged. The second half ('two identical instances declare the same children') is a consequence of declarations holding no path (R31), not a further duty.
- **What it is for:** When the children a result declares change, the result's content must change too. Otherwise, after an edit, the core takes the parent as unchanged and leaves its children as they were.
- **A breach:** A scope kind's content hashes its members' names but not what a collection member is bound to. An edit changes that binding; the scope's result changes and its content does not, so the core does not look at the scope's children again and the collection keeps its old elements, where a newly started core shows the new ones.
- **Check:** Per kind: a test that two results differing in one declared child have different contents. The real member table hashes every field, and a new field left out fails to compile. The core itself covers only the children a running body declares. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/src/content.rs::Content::of_children; crates/reify-eval-instances/src/content.rs::tests::a_member_table_differing_in_one_thing_has_another_content (the survey of checks items 12 and 24)
- **Doubt:** The breach story assumes the core judges 'the parent's result changed' by its content (4.4: it goes on to a node's readers 'only if the node's content changed'); not run.
- **Note for review:** A special case of O7, with one thing O7's wording leaves to inference: the core folds into a node's content the children a running body declares, but not the children a result declares, so for those the kind's own `content` is the only cover.

#### R51. a kind whose body declares children

Within one run a body does not declare one step with two different declarations.

> Line 392: “declaring it with a different declaration ends the run with a failure”

- **What the text says the core does:** the run ends with a failure; the same declaration again names the same child
- **Mark:** **c** cannot break silently (error in the design (ruling 2.3))
- **Why that mark:** The core covers the whole of it: a second declaration at a step already declared in the run, differing from the first, ends the run with the failure 'conflicting child' naming the step, and the same declaration again names the same child. No wrong answer is possible (c). Ruling 2.3 of 2026-12-07 does not count this among the two refusals: it calls 'two different declarations at one step' an error in the design that stays meaning (meaning).
- **Changed after the critic:** The marking seat wrote 'no answer that depends on which declaration came first'. The crate's test shows the child first declared answers its value when the two are declared in separate requests. That this is fixed by the snapshot rests on R03 (a body repeats itself).
- **What it is for:** A body that declares one step two ways in one run is ended with a named failure. The child at that step exists as first declared (line 389: 'a child a run declared exists from then on ... however the run ends').
- **A breach:** An expression's body declares the child at one call site as a plate 5 mm thick and, later in the same run, at the same step as a plate 2 mm thick. The run ends with the failure 'conflicting child' naming the step.
- **Check:** The core refuses, for every kind. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/failure.rs::Failure::ConflictingChild; crates/reify-eval-core/tests/eval_core/children.rs::two_declarations_at_one_step_in_one_run_fail_the_run
- **Note for review:** Enforced by a named failure for every kind, so it needs no obligation; by ruling 2.3 the failure is an error in the design (meaning), not one of the two refusals.

#### R52. a kind whose body declares children

The step a body chooses for a child is the chain of call sites and iteration indices, not the argument values; inside an iteration the child keeps its path only while the order holds.

> Line 392: “The step is the chain of call sites and iteration indices from the body's own expression to the place, not the argument values.”

- **Also relied on at lines:** 418, 421
- **Mark:** **promise**: a place keeps its path across re-elaboration (7.5): demand, selection and what was there last time survive; also cost
- **Why that mark:** No answer about the design is at stake: under a breach every place that exists answers what its declaration computes, in the plain interpreter and in the core. What moves is the place: a child named from its argument values is at another path after every change of an argument, so whatever was attached to the path is lost: the host's demand and selection (the old path answers 'absent') and, once built, what was there last time (cost). It is the design's meaning of a place (model item 9; 7.5, 'A path is stable across re-elaboration'), a service to the host. Owner: this contract and the kind that declares the children (the form of the step was decided by leaf theta, #10560).
- **What it is for:** A child made in the middle of an expression is named by where the call is written, not by what it was given, so that it stays the same place when its arguments change. What the user has selected or is looking at, and what the place had last time, are found by that place.
- **A breach:** An adapter names the child for `fea(beam, load)` by a hash of the argument values. The user selects that FEA result and drags the load: at every tick the child is at a new path, the selected path answers 'absent', and (once built) the FEA finds nothing from last time to start from. Every answer shown is still right.
- **Check:** Not surveyed. Would expose it: change an argument and ask whether the child is at the same path. A toy test covers paths per call site; the real adapter builds its steps from numbered call sites. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/children.rs::one_inner_call_site_reached_from_two_outer_calls_gets_two_paths; crates/reify-eval-instances/src/step_map.rs
- **Doubt:** The second quoted sentence (line 418, a child inside an iteration keeps its path only while the order holds) is a stated limit of this rule, not a requirement.
- **Note for review:** Not needed for a right answer; it is what makes the promise of 7.5 to the host true (demand, selection and what was there last time survive), so whether it joins the list depends on whether the list is about right answers only or about every promise of the core.

#### R53. the collection kind

Each element of a collection has exactly one step; the other form of address is a lookup.

> Line 420: “but each element has exactly one step; the other form of address is a lookup.”

- **Mark:** **layer**. Not a separate requirement (see R45)
- **Why that mark:** The text says the core does not care how elements are addressed. One step per element is R45b for collections: an element that is a node at two steps is two places, and selecting or supposing one leaves the other as it was. The children-per-node limit (7.6) counts steps, so a second step per element would also halve the size at which a collection fails that limit. Owner: the instance design (the collection kind).
- **What it is for:** Each element of a collection is one place, reached by position or by key and not both, so that selecting it, or a solve choosing it, means one thing.
- **A breach:** As R45b: a collection that makes each element a full node both at [2] and at {'m6'} has two places for one bolt; a trial that changes one leaves the other.
- **Check:** Not surveyed. Would expose it: compare a collection's steps with the number of its elements. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Not a separate requirement:** A special case of R45b.
- **Note for review:** Another layer's meaning (the instance design's collection kind); a special case of R45b, not a separate obligation.

#### R54. a kind with a configurable work limit

Where a kind makes its own work limit configurable, the body reads the setting, so it is in the key.

> Line 430: “(O5), where the kind makes it configurable.”
> Line 430: “The body reads the setting, so it is in the key.”

- **Mark:** **a** answer. Not a separate requirement (see R01)
- **Why that mark:** O1 (R01) applied to one setting. A limit taken from anywhere but a read makes the answer depend on something other than the snapshot, in the plain interpreter too, and in the core it leaves a stored 'ran out' in place when the limit changes.
- **What it is for:** A kind that lets its own work limit be set must learn the limit by reading it as a setting. Then a result that ran out at one limit is not found again when the limit is raised.
- **A breach:** A solver kind takes its iteration limit from an environment variable. At 50 it stores 'ran out'; the user raises the variable to 500 and every identical problem still answers the stored 'ran out', because nothing the body read has changed.
- **Check:** As O1's: the order check and the sampled re-run, neither of which sees a value read from outside that stays the same between two runs. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/sequences/order.rs::a_kind_whose_answer_depends_on_the_order_of_requests_is_caught (the survey of checks)
- **Not a separate requirement:** It is O1 for one setting; R01's own list of other appearances already holds this line (427).
- **Note for review:** A special case of O1, not a separate requirement; it is grouped with kinds that declare children but is not about them.

#### R55. the scope or instance kind

A declaring scope binds an argument without reading it.

> Line 186: “a declaring scope binds an argument without reading it”

- **Mark:** **layer**; also cost
- **Why that mark:** The core makes it possible (line 72: 'The declaring node does not read a place by binding a child to it'); this sentence says a scope kind uses that. A scope that read each argument in order to pass it on would still answer rightly, in the plain interpreter and in the core; it would run again, and have every child's declaration compared, whenever a literal argument changed (growth requirement G1). It is not about memory or stopping, so not d.
- **Changed after the critic:** Marked cost by the marking seat. The critic worked the ring through: an argument that reads a sibling member must resolve a path under the declaring scope, which reads the scope's result (line 259), so a scope that reads that argument waits on itself and answers 'cycle' for an ordinary design. Same class as R65: a rule of construction whose breach the core answers with 'cycle', or with extra work.
- **What it is for:** A scope hands an argument on to a child without looking at it, so that changing the argument's value disturbs the child that uses it and not the scope and all its other children.
- **A breach:** A scope kind reads each argument's value in order to bind it into its child. Changing one literal argument now changes something the scope read: the scope's body runs again and all N of its children's declarations are compared, at every tick of a slider. The answers are unchanged.
- **Check:** Not surveyed. Would expose it: growth requirement G1 on the instance kinds (change one literal argument and count the scope's body runs). Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** Stated in 3.1 as a consequence of how source is cut into units, so it may describe the instance design and not require it; section 7.3 says of the like choices 'The core permits either'. Where the argument reads a solve below the scope, such a read could also close a ring and answer 'cycle' (the ground of R65); not worked through.
- **Note for review:** Not an obligation: a design note for the instance kinds that serves growth requirement G1; it is grouped with kinds that declare children but is about what a scope reads.

#### R78. the instance kinds

A guarded member answers "absent" under a false guard, and under an undefined guard the failure "presence undetermined" (counted with undetermined verdicts, not as an error).

> Line 406: “under a false guard its answer is "absent", and under an undefined one it is a failure, "presence undetermined" (counted with undetermined verdicts, not as an error)”

- **Mark:** **layer**
- **Changed after the critic:** Row added after the critic's review.
- **What it is for:** What a guarded member answers is the language's meaning, which the instance kinds carry out. "The core permits either" (line 407) is about which node reads the guard, not about this.
- **A breach:** An instance kind that answered "absent" under an undefined guard would make an undetermined design read as one in which the member is simply not there. (The seat's example.)
- **Check:** The instance crate's corpus. Built: partly. Reaches kinds outside the core crate: partly.
- **Doubt:** Not surveyed; the check field is a pointer, not a verified test.
- **Note for review:** Added by the critic: it had been left out with the permitted designs of section 7.3. It bears on R34: the built adapter turns this one failure into a value for a reader.


### Chunk F. Kinds that use a resource (a kernel, a solver library) and the authors of resource types

#### R56. a kind that uses a resource

A kind reads a held thing through its Held inside the section that uses it (never copies a value out of a Held before the section starts).

> Line 335: “so a kind reads a held thing through its `Held` inside the section that uses it”

- **Mark:** **b** store
- **Why that mark:** A held thing can meet a kernel that did not make it only where a store is handed from one core to another (2.4); the plain interpreter has one kernel and hands nothing over, so its answers are not at stake. The core refuses the wrong read only where the read goes through the `Held` inside a section (a panic naming both cores, and the resource dead from then on); the requirement is what puts the read where that refusal can see it. A value copied out of the `Held` beforehand is checked by nothing, so the refusal does not cover the requirement and the mark is not c.
- **What it is for:** A kind that uses something living inside a kernel must reach it through its wrapper, inside the piece of work that uses it. Then, if results are ever handed to a core whose kernel never made that thing, the mistake stops loudly; a copied address would be followed into the wrong kernel.
- **A breach:** A measuring kind copies a shape's address out of its wrapper in the body and uses the copy inside a section. The shape it measures was stored; the store is handed to a second core with a kernel of its own, and the section follows the address into a kernel that never made the shape. Read through the wrapper, the same mistake panics naming both cores.
- **Check:** The core's panic covers a read through the wrapper on a kernel that does not reach the thing; nothing checks that a kind reads only that way. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/src/held.rs::Held::deref; crates/reify-eval-core/tests/eval_core/seeding.rs::a_seeded_shape_measured_on_a_kernel_in_a_world_of_its_own_panics_naming_both_cores (the survey of checks)
- **Doubt:** Held::deref checks nothing when it is called off a resource's thread, so a body can read a held thing outside any section; whether that also breaks the kernel's one-thread rule (O4) the text does not say.
- **Note for review:** Added on 2026-12-09 and worded as an instruction ('so a kind reads ...'); it is in none of O1 to O10 though it completes O10 (wrap what you keep; read what you wrapped only through the wrapper, inside a section), and the core cannot check the half an author can break.

#### R57. the author of a resource type

Each kernel can free one shape (a precondition of the geometry kinds). OCCT can; the other kernels cannot yet.

> Line 341: “This needs each kernel to free one shape.”

- **Mark:** **d** resources
- **Why that mark:** About memory only: with a kernel binding that cannot free one shape, memory grows for the whole session (the text says so) and no answer changes. It is the resource author's half of O10 (R18): O10 has the body wrap what it keeps so that it is released, and this says that a release must exist and do something.
- **Changed after the critic:** Reworded in the contract on 2026-12-13 (Leo's ruling of esc-11803-1): OCCT can free one shape (task #10550); the others cannot yet.
- **What it is for:** Whoever wraps a kernel for the core must give a way to free one shape. Without it the shapes of every edit stay in the kernel until the program ends.
- **A breach:** A kernel binding whose release of a shape does nothing: every tick of a slider makes new shapes, the store drops the old entries, and the kernel's memory still grows for the whole session (line 338).
- **Check:** A count of things alive in the resource after results are dropped. The core counts wrapped things on its toy kernel; no real kernel is on the core yet. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/src/held.rs (the survey of checks)
- **Note for review:** A precondition on kernel bindings, stated as a fact about today's kernels; it is O10's purpose seen from the resource author's side, a special case and not a new obligation, and it binds whoever writes the first geometry kind.

#### R58. a solve kind using a callback library

A solver library that calls back synchronously runs on a thread of its own, outside any pool a body can wait for, with a bridge turning each callback into a request; a library that holds a process-wide lock across its callbacks cannot be hosted.

> Line 178: “runs on a thread of its own, outside any pool a body can wait for, with a bridge that turns each callback into a request the solve body waits on”
> Line 178: “A library that holds a process-wide lock across its callbacks cannot be hosted this way.”

- **Mark:** **d** resources. Not a separate requirement (see R09)
- **Why that mark:** About threads and stopping. A library whose callback needs an answer that only the solve body can ask the core for must not run where the body is waiting for it to return, or neither moves. This is how a solve kind keeps O4's second unchecked clause (R09: a section does not block on anything a body or the host would have to supply) with a library that calls back. No answer is at stake: a breach is a hang. The last sentence (a library that holds a process-wide lock across its callbacks cannot be hosted) is a limit, not a duty.
- **What it is for:** A solver library that calls back for values must be run so that the solve's body is free to fetch each value. Run inside the body's own piece of kernel work, the library and the body wait for each other for ever.
- **A breach:** A solve kind calls a library inside a section, and the library's callback blocks until it is given a constraint's value, which only the solve body can ask the core for. The body is waiting for the section to return; neither moves, and that resource's thread is stuck for the session.
- **Check:** None for the blocking: the core pins, as a program that compiles, that a section may block on a channel. A body that waits on anything but the core ends with a failure outside the inputs. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/loopholes/section_blocks_on_a_channel.rs (the survey of checks); crates/reify-eval-core/src/failure.rs (OutsideFailure::WaitedOutsideCore)
- **Not a separate requirement:** A special case of O4's second unchecked clause (R09), written as a recipe.
- **Doubt:** No bridge exists in the core crate (no 'bridge' or 'callback' in its src); whether a kind can build one from cx.exclusive alone was not tried.
- **Note for review:** A special case of O4's second unchecked clause (R09), written as a recipe; it binds whoever hosts the first library that calls back (the solve plan), nobody today.

#### R79. a kind that uses a resource, and the author of a resource type

Neither a release of a held thing nor the dropping of a resource may be the only thing that undoes an effect outside the process.

> Line 337: “so neither may be the only thing that undoes an effect outside the process”

- **Mark:** **d** resources
- **Changed after the critic:** Row added on 2026-12-14 when the list was brought up to main `e35b6afa25`. No seat reviewed it.
- **What it is for:** When the process exits, nothing still held is released and no resource is dropped. A kind whose release is what deletes a scratch file or frees a licence would leave it behind on every exit.
- **A breach:** A mesher writes a scratch file per mesh and deletes it in the mesh's release. On exit no release runs, and the files stay. (The seat's example.)
- **Check:** None. Built: no. Reaches kinds outside the core crate: no.
- **Doubt:** Read by the lead after the team finished; no seat or critic reviewed this row.
- **Note for review:** From the 5.5 paragraph Leo approved on 2026-12-13 (esc-11803-1). It is written as a consequence ('so neither may'), not in the list of obligations. It sits beside U8 (a body has no effect other than its result).


### Chunk G. The solve kind, the planning kinds and the instance kinds (section 8)

#### R59. the planning kinds

One solve per coupled group, living at the lowest scope that contains all its unknowns and constraints, and named by its first unknown.

> Line 449: “**One solve per coupled group.**”
> Line 449: “Its solve lives at the lowest scope that contains all of its unknowns and all of those constraints: `scope / solves / [group]`.”
> Line 451: “Here a group is named by its first unknown and its home is a place in the instance tree.”

- **What the text says the core does:** When groups re-form, results are found by content wherever the problem is unchanged; only the previous starting point of the unknowns that moved is lost.
- **Mark:** **layer**; also cost
- **Why that mark:** The core has nothing for a solve that other nodes do not use, and gives right answers whatever nodes the planning kinds declare: one solve over two unrelated groups, or a solve seated higher than it need be, breaks nothing of G0. The sentences fix the solve design's layout and, with it, the language's meaning that one failing group does not touch another (meaning). The core-side stake is growth requirement G1's fourth case (N independent groups, one edited: one solve runs), which is work and not an answer (cost). Owner: the solve design (docs/solve-specification.md, docs/prds/solve-on-the-core.md) and the instance plan.
- **What it is for:** Unknowns that must be chosen together get one solve, and unrelated ones get separate solves, so that one group failing leaves the others decided and an edit to one group solves that group again and no other.
- **A breach:** A planning kind makes one solve for a whole scope that holds three unrelated groups. A constraint that cannot be met in one leaves all three undecided, and an edit to one solves all three again.
- **Check:** Not surveyed. Would expose it: G1's fourth case on the real planning kinds. The instances crate has a scenario that counts solve runs, with the test solver. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::a_solve_runs_once_for_every_reader_of_its_owner
- **Doubt:** Line 446 seats a solve at the lowest scope that holds all its unknowns and constraints; line 448 adds that since 2026-12-12 a group lies within one owner. Whether the first still says anything the second does not was not settled here.
- **Note for review:** Another layer's meaning (the solve design's layout); the core needs it only for growth requirement G1.

#### R60. a solve kind

A solve reads its problem as data: which unknowns it owns, and the source of the constraints and objective.

> Line 455: “It **reads its problem as data**: which unknowns it owns, and the source of the constraints and objective.”

- **Mark:** **layer**; also a. Not a separate requirement (see R01)
- **Why that mark:** So far as the core needs anything here it is O1 (R01): a solve that learned its problem otherwise than by reads would not notice an edited constraint, and the plain interpreter's answer would depend on something outside the snapshot (a). Beyond that the sentence describes the solve design: the instance kinds supply the problem as a node a solve can read (meaning). Owner: the solve design and the instance plan (its `problem` node).
- **What it is for:** A solve gets its unknowns, constraints and objective by reading them, like anything else it uses, so that an edit to a constraint is seen and the solve runs again.
- **A breach:** A solve kind takes its constraints from a table the compiler filled at start-up and reads nothing: after an edit to a constraint the stored result of the solve is still found, because nothing the solve read has changed.
- **Check:** As O1's. The real `problem` node is built from source alone, and a scenario reads the core's counters to show nothing was evaluated to give it. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/problem_scenarios.rs::scenario_s1
- **Not a separate requirement:** As a requirement of the core it is O1 and nothing more; R01's own list of other appearances already holds this line (452). The rest describes the solve design.
- **Note for review:** A special case of O1 together with a description of the solve design; not a separate requirement.

#### R61a. a solve kind

A solve evaluates trials through a view, substituting every unknown it owns. Before the view it reads declarations, source, and what it is given from outside its instance; everything else it reads through the view.

> Line 456: “It **evaluates trials through a view**, substituting every unknown it owns.”

- **What the text says the core does:** Leans on O9: a read outside the view after it is opened ends the run with a failure.
- **Mark:** **layer**
- **Why that mark:** Line 453. The core does not need a solve to suppose all its unknowns: one left out is read, under the trial, as the solved part it is, which reads the solve, and a solve met again under its own view answers 'cycle' and decides nothing. That is a failure, the same in any order, and never a wrong value. With R46 it fixes what a solve supposes: its own unknowns, all of them and nothing else. Owner: the solve design.
- **What it is for:** A solve tries a candidate by supposing a value for every unknown it owns at once. One left out has no value until the solve itself has finished.
- **A breach:** A solve that owns x and y opens a view supposing only x. A constraint read through the view reads y, y reads the solve, and the solve has met itself under its own view: it answers 'cycle' and decides nothing.
- **Check:** Not surveyed. The core's rule that a solve reached again under its own view answers 'cycle' is watched by the trial-truth walks ('a ring at the opener'). Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/tests/eval_core/trial_truth/mismatch.rs (Check::RingAtTheOpener)
- **Doubt:** The trial-truth skill says that an opener reached again under its own view answering 'cycle' is what the engine does and is not settled as meaning.
- **Note for review:** Another layer's meaning (how a solve runs); under a breach the core answers the failure 'cycle', not a wrong value.

#### R61b. a solve kind

A solve evaluates trials through a view, substituting every unknown it owns. Before the view it reads declarations, source, and what it is given from outside its instance; everything else it reads through the view.

> Line 456: “Before that it reads declarations, source, and what it is given from outside its instance: the arguments, and the names of the writer of its braces, that its constraints can read.”

- **What the text says the core does:** Leans on O9: a read outside the view after it is opened ends the run with a failure.
- **Mark:** **layer**; also cost
- **Why that mark:** Line 453. What a solve takes in before its view is the meaning of what a solve is given: those things are held fixed across its trials, and they decide whether the solve follows an enclosing solve's trial (section 6). The core needs nothing here. A solve that takes in something that depends on its own answer gets 'cycle', which the ruling 'Reported Cycle' says is the answer. A solve that takes in more than its constraints can read is run again under every trial of an enclosing solve it had no need to follow (cost). Owner: the solve design and the instance plan (5.6, item 6).
- **What it is for:** It says what a solve is handed from outside and holds fixed while it tries candidates: the arguments and outside names its constraints can read, and no more.
- **A breach:** A sub's solve reads every argument its instance was given before opening its view, including `note`, which none of its constraints uses. `note` is the owner's unknown, so the sub's solve now depends on the owner's trial and is run again under each one. The answers are the same and the work is not.
- **Check:** A scenario that counts solve runs: writing the owner's unknown for an argument the sub's constraints never read costs no more solves. With the test solver only. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::scenario_s10
- **Note for review:** Another layer's meaning (what a solve is given: the ruling 'Reported Cycle' and the instance plan), not a condition of the core.

#### R61c. a solve kind

A solve evaluates trials through a view, substituting every unknown it owns. Before the view it reads declarations, source, and what it is given from outside its instance; everything else it reads through the view.

> Line 456: “Everything else it reads through the view.”

- **What the text says the core does:** Leans on O9: a read outside the view after it is opened ends the run with a failure.
- **Mark:** **c** cannot break silently (ruled refusal). Not a separate requirement (see R17)
- **Why that mark:** Line 453. This is O9 (R17) said of a solve: once the view is open, every read goes through it. The core refuses a breach for every kind: a read outside the view after one is opened ends the run with a failure. Which things are 'everything else' is R61b.
- **What it is for:** After its view is open, a solve that reads anything outside the view is ended with a failure (O9). The other half of the clause, that it does not read 'everything else' before the view either, is not refused: such a read is held fixed across trials, or ends as 'cycle' where it depends on the solve's own answer (line 453); that half goes with R61b.
- **A breach:** A solve opens its view, reads one trial, then reads a setting directly: its run ends with the failure 'read outside view'.
- **Check:** The core refuses, for every kind. Built: yes. Reaches kinds outside the core crate: yes. Evidence: crates/reify-eval-core/src/failure.rs::Failure::ReadOutsideView; crates/reify-eval-core/tests/eval_core/views.rs::read_outside_view_after_opening_it_fails_the_run (the survey of checks)
- **Not a separate requirement:** The half after the view is O9 (R17) restated for a solve.
- **Note for review:** O9 restated for a solve; not a separate requirement.

#### R62. a solve kind

A solver that assigns unknowns one at a time gives the unassigned ones an outcome that says so.

> Line 456: “A solver that assigns unknowns one at a time gives the unassigned ones an outcome that says so.”

- **Mark:** **layer**
- **Why that mark:** It is how a solver that assigns one unknown at a time keeps R61a. The core takes any outcome a view supposes, a failure or 'absent' included, and works out the rest under it. A solver that supposed a made-up value instead would judge constraints against a design nobody proposed; one that left the unknown unsupposed would meet itself and answer 'cycle'. Either is the solver's own search going wrong or failing loudly, not a promise of the core. Owner: the solve design (docs/prds/solve-on-the-core.md).
- **What it is for:** A solver that fixes unknowns one after another must tell the design which unknowns it has not fixed yet, so that a constraint that needs one of them answers 'cannot tell yet' and not 'violated'.
- **A breach:** A one-at-a-time solver supposes 0 for the unknowns it has not reached. The constraint x + y == 10, read under 'x := 3, y := 0', answers violated, and the solver throws x = 3 away although y = 7 would have fitted.
- **Check:** Core side only: a walk over views that suppose 'absent' or a failure at a place. Nothing checks a solver. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/trial_truth/families/cells.rs, crates/reify-eval-core/tests/eval_core/trial_truth/families/guard.rs and crates/reify-eval-core/tests/eval_core/trial_truth/families/count.rs; `substitution` in crates/reify-eval-core/tests/eval_core/sequences/reference.rs; and G0's draws in crates/reify-eval-core/tests/eval_core/sequences/probe_draws.rs, crates/reify-eval-core/tests/eval_core/sequences/solve_draws.rs and crates/reify-eval-core/tests/eval_core/sequences/on_trial_draws.rs
- **Note for review:** Another layer's meaning (a solver's method); it binds nobody until a one-at-a-time solver is built on the core.

#### R63. a solve kind

A solve's result gives each unknown it owns a decision: its value, or the reason it has none. Deciding nothing for an unknown is a value (undefined, with the reason), not a failure, and does not take the other unknowns with it.

> Line 457: “Its **result** gives each unknown it owns a decision: its value, or the reason it has none.”
> Line 459: “**A solve that decides nothing for an unknown** still answers a value: that unknown is undefined, with the solve's reason.”
> Line 459: “One part of a solve's unknowns with no answer does not take the others with it.”

- **Also relied on at lines:** 492
- **Mark:** **layer**
- **Why that mark:** What a solve answers is the language's meaning of `auto`, ruled in Leo's words ('A value', 2026-12-09; '2-4 LGTM', 2026-12-10). The core stores and shares a value and a failure alike and needs neither choice. A solve kind that returned one failure for the whole solve would be a wrong implementation of the language, as any kind that computes the wrong thing is. Owner: docs/solve-specification.md Part 6; the instances crate's decision type carries it.
- **What it is for:** A solve tells each of its unknowns either its value or why it has none, one by one. An unknown it could not decide is undefined with that reason, and the unknowns it did decide keep their values.
- **A breach:** A solve that owns a and b finds a value for a and none for b, and returns a failure for the whole solve. Now a is blocked too, and every reader of either shows a failure, where the ruling says a has its value and b is undefined with the solve's reason.
- **Check:** Not surveyed. Catalogue entries and scenarios with the test solver; a unit test that a decision's content covers its value and its reason. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/src/decision.rs::tests::a_decision_s_content_covers_its_value_and_its_reason; crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::scenario_s7
- **Note for review:** Another layer's meaning (the solve specification), not a condition of the core.

#### R64. the planning kinds

Planning reads declarations only, never values. Structure under a guard or a count is reported as "present if". Which constraints count for an unknown is decided from the source, before anything runs.

> Line 472: “**Planning reads declarations only, never values.**”
> Line 472: “Structure under a guard or a count is reported as "present if", with the guard or count as data.”

- **Also relied on at lines:** 465
- **What the text says the core does:** Without this rule a plan could read a value that reads a solve that reads the plan.
- **Mark:** **layer**; also cost
- **Why that mark:** The text says the three rules 'are what lets the core give answers that do not depend on order'. By the marking seat's reading the core does not need this rule for that. A plan that reads a value that reads a solve that reads the plan is a ring of running bodies, and 7.7 gives every node on it the failure 'cycle', described the same wherever it was entered; a plan that reads a value outside any ring is an ordinary reader. So under a breach answers are still a function of the snapshot. What the rule buys is that a design with a solve has an answer other than 'cycle' (meaning: a rule of construction for the planning kinds), and that planning does not run again when a value changes (cost: G1's fourth case). Owner: the solve design (docs/solve-specification.md, docs/prds/solve-on-the-core.md) and the instance plan (5.6 item 5: the problem is computed from source alone).
- **Changed after the critic:** The core's response to a breach: 'cycle', or extra work.
- **What it is for:** The node that works out which unknowns and constraints belong together looks only at what is written, never at computed values. If it looked at a value that a solve decides, it would wait for the solve while the solve waits for it, and the design would answer 'cycle'.
- **A breach:** The text's case: a planning kind reads a guard's value to decide whether a guarded constraint belongs to a group. The guard reads an unknown, the unknown reads its solve, the solve reads the plan: every node on that ring answers 'cycle', in whatever order they are asked, for a design that has a solution.
- **Check:** Ask for an instance's problem and read the core's counters: no cell, guard, count or constraint was evaluated to give it. Built as one scenario for the real `problem` node; nothing stops a new planning kind from reading a value. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/problem_scenarios.rs::scenario_s1
- **Tested:** On 2026-12-16, the F1 and F2 tests, `crates/reify-eval-core/tests/eval_core/how_groups_are_formed.rs::a_plan_reading_a_value_on_a_ring_answers_cycle_on_the_ring_in_every_order_and_mode` and `crates/reify-eval-core/tests/eval_core/how_groups_are_formed.rs::a_plan_reading_a_value_outside_any_ring_answers_as_an_ordinary_reader_in_every_order_and_mode`, showed that a plan that reads a value ends as 'cycle' on every node of the ring, or as an ordinary reader that runs again, the same in every order, on a seeded store and after an edit.
- **Doubt:** Answered on 2026-12-16 by the Tested bullet above, a test with a plan that reads a value. It read: "That the core stays order-independent without the rule rests on reading 7.7 and G0, not on a test with a plan that reads a value; the earlier reading (the sort record, S8-034) classed this rule as serving order-independence."
- **Note for review:** Line 467 says the three rules 'are what lets the core give answers that do not depend on order'. Two seats could not build a case where a planning node that reads a value gives an answer that depends on order or on what is stored: each case ends as the failure 'cycle', the same from any entry (7.7), or as extra work. By that reading the rule buys an answer other than 'cycle' for a design that has one, and no planning again when a value changes; it is not what order-independence rests on.

#### R65. the scope kind

A scope's own result does not read its planning nodes; they, and the node that declares one solve per group, are fixed children of the scope.

> Line 473: “**A scope's own result does not read its planning nodes.**”
> Line 473: “They, and the node that declares one solve per group, are fixed children of the scope.”

- **Mark:** **layer**; also cost
- **Why that mark:** As R64. A scope whose result waits for its planning node, while the planning node needs the scope's declarations, is a ring: 'cycle' at the scope, the same in any order. And a scope whose result depended on a plan would be answered again, with every child's declaration compared, whenever the plan changed (cost, G1). It is a rule of construction that lets the instance and planning kinds work at all, not a condition for the core's answers. Owner: the instance plan and the solve design.
- **What it is for:** A scope lists its members without waiting for the nodes that plan its solves; those nodes are always there as its children. Otherwise the scope and its planning would wait for each other.
- **A breach:** A scope kind's body reads its own planning node to decide which members to declare. The planning node needs the scope's declarations, which come from the scope's result, which is waiting for the planning node: 'cycle' at the scope, and nothing under it answers.
- **Check:** Not surveyed. Would expose it: the reads of a scope's answer (core.reads) name no planning node; or G1's fourth case. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Tested:** On 2026-12-16, the F3 test, `crates/reify-eval-core/tests/eval_core/how_groups_are_formed.rs::a_scope_whose_result_reads_its_planning_node_answers_cycle_at_it_and_below_it_in_every_order_and_mode`, showed that a scope whose result reads its own planning node answers 'cycle' at the scope and at every path below it, the same in every order, on a seeded store and after an edit.
- **Doubt:** Answered on 2026-12-16 by the Tested bullet above. It read: "As for R64: read, not tested."
- **Note for review:** As R64: a rule of construction for the scope kind; a breach ends as 'cycle' at the scope or as extra work.

#### R66. the planning kinds

Unknowns of different owners are never one group; each instance decides its own unknowns from what it is given.

> Line 474: “**Unknowns of different owners are never one group.**”
> Line 474: “Each instance decides its own unknowns from what it is given, and a group lies within one owner.”

- **Also relied on at lines:** 451
- **What the text says the core does:** Where two solves each need the other's answer first they are a loop (section 6): both fail the same way whichever is asked first, unless the only fitting set of values is answered.
- **Mark:** **layer**
- **Why that mark:** Ruled as meaning in Leo's words ('Nesting is the meaning', 2026-12-12): each instance decides its own unknowns from what it is given. The core would run a group that crossed two owners as it runs any solve, and the text itself says what the core does where solves need each other (a loop: both fail the same way, or the only set that fits is answered) and where one is given what the other chooses (the inner one is worked out under each trial of the outer). So the core needs nothing of the planning kinds here; a planning kind that merged owners would implement another language. Owner: docs/solve-specification.md Part 6.
- **What it is for:** An unknown is decided inside the instance that owns it, from what that instance is given. A constraint written outside can check the result and cannot move it.
- **A breach:** A planning kind puts a parent's unknown and its sub's unknown into one group. The sub's value now moves to satisfy the parent's constraint, where the ruling says the parent's constraint only checks it.
- **Check:** Not surveyed. Catalogue entries on who decides an unknown and a nesting scenario, with the test solver. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::scenario_s6; crates/reify-eval-instances/tests/corpus/unknowns/child-auto-decided-per-instance.toml
- **Tested:** On 2026-12-16, the F4 test, `crates/reify-eval-core/tests/eval_core/how_groups_are_formed.rs::one_group_across_two_owners_answers_the_same_in_every_order_and_mode`, showed that one toy solve whose group holds a parent's unknown and its sub's (the sub's taking the parent solve's answer through a passed binding) answers as a fresh evaluation, the same in every order, on a seeded store and after an edit.
- **Note for review:** Another layer's meaning (the solve specification); of the three rules it is the one least about the core, since the loop and nesting rules of section 6 hold whatever groups are formed.

#### R67. a solve kind

A solve handed a group larger than the values require leaves out what is absent and answers each part that is then independent on its own.

> Line 472: “the solve leaves out what is absent, and answers each part that is then independent on its own”

- **Mark:** **layer**
- **Why that mark:** What a solve does with a group larger than the values need is the language's meaning (Leo, '2-4 LGTM', 2026-12-10). The core needs nothing: under a view a guarded thing is present or absent as the trial makes it (section 6, 'Structure follows'). Owner: docs/solve-specification.md Part 6.
- **What it is for:** A group is formed from what is written, so it can hold things that turn out absent. The solve drops those, and where the rest falls into separate parts it answers each part by itself.
- **A breach:** A group lists an unknown k under a guard that is false. A solve that still tries values for k, or reports the whole group undecided because k has none, answers otherwise than the ruling: k is absent and left out, and the rest is decided.
- **Check:** Not surveyed. A scenario and a catalogue entry, with the test solver. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::scenario_s3; crates/reify-eval-instances/tests/corpus/unknowns/absent-sub-unknown-left-out-of-solve.toml
- **Note for review:** Another layer's meaning (the solve specification), not a condition of the core.

#### R68. the planning kinds and a solve kind

An applied purpose's constraints are verdicts against the result and are never part of a solve's problem.

> Line 467: “its constraints are verdicts against the result and are never part of a solve's problem”

- **Mark:** **layer**
- **Why that mark:** A purpose only checks: the language's meaning (Example 9; the instance plan, 5.6 item 10). The core has no notion of a purpose. A planning kind that listed a purpose's constraint in a problem would answer another language. Owner: the instance plan and the solve specification.
- **What it is for:** A purpose applied to a design judges the result and never steers a solve.
- **A breach:** A planning kind lists a purpose's constraint in the problem. The solve then looks for a value that satisfies the purpose and finds none, where the ruling says it decides 2 mm from the definition's own constraints and the purpose's constraint is reported violated.
- **Check:** Not surveyed. A scenario (the problem lists nothing at or below the purpose) and catalogue entries, with the test solver. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/solve_scenarios.rs::scenario_s4; crates/reify-eval-instances/tests/corpus/purposes/purpose-inside-owner-still-only-checks.toml
- **Note for review:** Another layer's meaning (the language's purposes), not a condition of the core.

#### R69. the constraint kind

A constraint outside the instance that decides an unknown is checked against the result, and its verdict names the unknown it could not reach.

> Line 464: “its verdict names the unknown it could not reach”

- **Mark:** **layer**
- **Why that mark:** What a verdict says of a constraint that could not reach an unknown is the language's diagnostics (ruled 2026-11-25, 'Who decides an unknown'). The core needs of it only what it needs of any verdict: that it names things by ref (R27) and that its content covers what it says (O7). Owner: the instance plan (the constraint and verdict kinds).
- **What it is for:** When a constraint written outside an instance is violated by a value the instance decided for itself, the report says which unknown the constraint could not move, so the user knows why it was not satisfied.
- **A breach:** A parent's constraint on a child's `auto` is violated and its verdict says only 'violated'. The user is not told that this constraint could not move the value because the child decides it.
- **Check:** Not surveyed. A catalogue entry exists for 'checked by the parent only' and waits on a real solve; whether anything asserts that the verdict names the unknown was not looked at. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-instances/tests/corpus/unknowns/definition-autos-only-checked-by-parent.toml
- **Note for review:** Another layer's meaning (the language's diagnostics), not a condition of the core.

#### R70. a solve kind

Where the solve design stands (line 473 and 475): a constraint whose guard reads an unknown is present or absent in each trial; no limit on a group's size and never a simplified problem; an unknown inside structure another unknown of the group controls, and a problem mixing pose and real unknowns, answer "not built yet".

> Line 476: “A constraint whose guard reads an unknown: present or absent in each trial, and judged by the trial.”
> Line 476: “A group's size: no limit, and never a simplified problem; what bounds a solve is its solver's settings.”
> Line 476: “An unknown inside structure that another unknown of the same group controls: the failure "not built yet", until Leo decides the next steps of solving power.”
> Line 478: “One problem that mixes pose and real unknowns answers "not built yet".”

- **What the text says the core does:** Answers "not built yet".; The failure "not built yet".
- **Mark:** **layer**
- **Why that mark:** Records of rulings on the solve design ('That line', 'No special rule: 40 mm', '2-4 LGTM', 'Through trials first'): what a solve answers in four cases, for the solve kind to implement. One has a shadow on the core's side: 'what bounds a solve is its solver's settings' is O5 (R10), with the setting read as R54 says. Owner: docs/solve-specification.md Part 6 and docs/prds/solve-on-the-core.md.
- **What it is for:** It records what the solve does in cases that were left open: a constraint whose guard depends on an unknown is judged trial by trial; a large group is never swapped for a simpler problem; two cases answer 'not built yet'.
- **A breach:** A solve kind that meets a group too large for its method quietly solves a simpler problem and answers values that satisfy only some of the constraints, where the ruling says never a simplified problem; or it answers a guess for a problem that mixes pose and real unknowns, where the text says 'not built yet'.
- **Check:** Not surveyed. No real solve kind is built; the plan's leaves are open. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Note for review:** Another layer's meaning (the solve specification and its plan); not requirements of the core, and they bind nobody until a real solve kind is built.

#### R76. the planning kinds and the instance kinds

Who decides an unknown: each written `auto` is one decision made where it is written; written in a definition it is decided inside each instance by the constraints inside that instance that the source lets it affect; an instance that an argument's expression makes belongs to the writer; `let` and `sub` behave the same way.

> Line 463: “**Each written `auto` is one decision, made where it is written.**”
> Line 464: “it is decided inside each instance of that definition, by the constraints inside that instance that the source lets it affect”
> Line 466: “An instance that an argument's expression makes is not inside the instance that receives the argument”

- **Mark:** **layer**
- **Changed after the critic:** Row added after the critic's review.
- **What it is for:** These are Leo's rulings on what a solve means. The kinds that build a solve's problem carry them out; a planning kind that counted an outside constraint for an unknown would move a value the ruling says is only checked.
- **A breach:** A planning kind puts a constraint written outside an instance into the problem of an unknown written inside it: the unknown takes a value the outside constraint chose, where the ruling says that constraint is checked against the result and cannot change it. (The seat's example.)
- **Check:** The instance crate's solve scenarios, with its test solver. Built: partly. Reaches kinds outside the core crate: partly.
- **Doubt:** Not surveyed row by row; the check field is the same as for R66.
- **Note for review:** Added by the critic: these lines bind the planning kinds exactly as R66, R68 and R69 do and were not itemised. Another layer's meaning (the solve specification and the instance plan).


### Chunk H. The expression evaluator's adapter

#### R71a. the expression evaluator's adapter

The adapter runs the evaluator against the answers it has, notes what was missing, waits for those, and runs it again: once per round of refs that could only be computed from earlier answers.

> Line 177: “Its adapter runs it against the answers it has, notes what was missing, waits for those, and runs it again.”

- **What the text says the core does:** That has its own counter.
- **Mark:** **layer**
- **Why that mark:** Line 176. The evaluator cannot wait, and reads a missing answer as undefined, 'the same as a real `undef`'. The requirement inside the sentence is that a pass that met a missing answer is never the answer: the adapter runs the evaluator again. An adapter that returned such a pass would answer undefined for a design that has a value, in the plain interpreter too, with nothing to mark it. How the rounds are arranged is, as the text says, the adapter's own business.
- **Changed after the critic:** Marked a by the marking seat. The critic: the adapter's rounds are inside one run and start with no answers, so answering from a first pass gives the same result on every core in every order. It is wrong against the language, not against the snapshot, which is the ground on which the solve rows and U6 are 'layer'.
- **What it is for:** The expression evaluator cannot stop and wait for a value it needs, so the adapter must run it again once the value has arrived, and must never give out a result worked out while something was still missing.
- **A breach:** An adapter returns the value of the first pass. In `width * 2`, width has not been answered yet and reads as undefined: the cell answers undefined for a design where width is 5 mm, and nothing marks it, because a stand-in undefined looks like a real one.
- **Check:** Not surveyed as such. The catalogue of expected answers, run through the real adapter in both orders and against fresh evaluations, would show a wrong value for an entry it covers. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-instances/tests/corpus_runner/evaluate_step.rs::every_ready_entry_answers_as_it_expects; crates/reify-eval-instances/src/adapter/rounds.rs
- **Doubt:** The built adapter gives a missing answer a stand-in of its own ('not here yet', which every operation passes on), not undefined; line 176 describes the kept evaluator.
- **Note for review:** Binds one kind, the evaluator's adapter; the duty inside it (never answer from a pass that met a missing answer) changes answers and is in none of O1 to O10, though the text says no other kind is shaped by it.

#### R71b. the expression evaluator's adapter

The adapter runs the evaluator against the answers it has, notes what was missing, waits for those, and runs it again: once per round of refs that could only be computed from earlier answers.

> Line 525: “The exception is the expression evaluator, which its adapter runs once per round of refs that could only be computed from earlier answers.”

- **What the text says the core does:** That has its own counter.
- **Mark:** **cost**
- **Why that mark:** Line 522. A bound on repeated work, stated as the exception to growth requirement G4: one run of the evaluator per round, where a round asks at once for everything the pass found missing. A breach (one missing answer per run) gives the same answers with more runs. It is not about memory or stopping, so not d.
- **What it is for:** The adapter may run the evaluator more than once, but only once for each batch of values that could not have been asked for earlier, so that the repeated work stays small.
- **A breach:** An adapter that asks for one missing value at a time, and runs the evaluator again after each, runs a sum over ten thousand cells ten thousand times. The answers are right.
- **Check:** Not surveyed. A count of evaluator runs per unit; the text says 'That has its own counter', and none was found among the core's counters. Built: no. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/src/counters.rs
- **Doubt:** The counter may live where the marking seat did not look; only the core's Counters and the instances crate's host were searched.
- **Note for review:** A growth allowance for one kind, not an obligation; the counter the text promises for it was not found.

#### R72. the expression evaluator's adapter

A pass that met a missing answer declares no child, so nothing is ever made from a stand-in value.

> Line 177: “A pass that met a missing answer declares no child, so nothing is ever made from a stand-in value.”

- **Mark:** **layer**
- **Why that mark:** A child a run declared exists in the snapshot from then on, however the run ends (7.1). A child made from a stand-in value is therefore an instance, or an FEA run, of a design nobody wrote: it has a path, is counted against the children limit and can be shown, in the plain interpreter too (a). Where the finished pass declares the same step with the real declaration, the core ends the run with 'conflicting child' (c), so that a valid expression answers a failure. Heavy work that nothing asked for is also run.
- **Changed after the critic:** As R71a. The marking seat's 'also c' is dropped: the named failure ('conflicting child') is here the wrong answer for a valid expression, and the stand-in child still exists.
- **What it is for:** While the adapter is still missing a value, it must not create anything from the stand-in it used in its place. Otherwise an instance or an analysis exists that the design never asked for, or the real one is refused because its place is taken.
- **A breach:** From the catalogue: `Plate(t: [5mm, 2mm][self.i])` with i not yet answered. A pass that declared the child anyway would make a Plate with t undefined at the call's step; the final pass declares the same step with t = 5 mm, and the summary shows two declarations at one path or two undetermined verdicts. Where the stand-in sends the pass down another branch, it declares a child the finished expression never reaches.
- **Check:** Catalogue entries for the real adapter (a stand-in held in a list or an option, an index, a default). The core's 'conflicting child' failure catches the case where the two declarations at one step differ. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-instances/tests/corpus/evaluator-reads/stand-in-inside-container-declares-no-child.toml; crates/reify-eval-instances/tests/corpus/evaluator-reads/determined-of-stand-in-declares-once.toml; crates/reify-eval-core/src/failure.rs::Failure::ConflictingChild (the survey of checks)
- **Note for review:** Binds one kind, the evaluator's adapter; it changes answers and is in none of O1 to O10 (the searching seat's U6 is the same duty for reads), so a list that is complete for that kind has to hold it.

#### R73. the expression evaluator

The evaluator must first read through one interface.

> Line 177: “The evaluator must first read through one interface.”

- **Mark:** **a** answer. Not a separate requirement (see R01)
- **Why that mark:** O1 (R01) for the evaluator: every read goes through one interface so that the adapter sees and records it. A read the adapter does not see is not recorded: the stored result does not notice an edit to what was read, and the plain interpreter's answer would depend on a map filled outside the snapshot.
- **What it is for:** Everything the expression evaluator looks up must go through one door that the adapter watches. A value fetched round the side is not noted as something the result depends on.
- **A breach:** The evaluator reads a cell's value straight from a shared map the adapter does not watch. The read is not recorded, so an edit to that cell leaves the stored result in place.
- **Check:** As O1's. The built adapter's reader says it is the one store a round reads. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/src/adapter/reader.rs
- **Not a separate requirement:** It is O1 for the evaluator. The sentences after it ('Today it reads a public map directly at six sites ...') are statements about the engine as built, which the head of the contract calls provenance, not maintained claims.
- **Doubt:** Whether the kept evaluator still has other channels was not checked beyond the reader's own module text.
- **Note for review:** A special case of O1 written as a step of the migration; the built adapter appears to have met it, so the sentence may now be provenance.

#### R74. the expression evaluator

Expressions are deterministic.

> Line 347: “Expressions are deterministic.”

- **Mark:** **a** answer. Not a separate requirement (see R16)
- **Why that mark:** O8 (R16) for the expression kinds. The text asserts that they may claim determinism, and the claim is true only if the evaluator gives the same bits for the same reads (no iteration in memory order, no clock, no random source). A false claim is stored without a mark, shared, and not handed to the fresh evaluation of G0.
- **What it is for:** The value of an expression must be exactly the same every time it is worked out from the same inputs, because the core stores and shares it on that understanding.
- **A breach:** A builtin walks a set in memory order and returns the first element; the expression kind says its result is deterministic. Two runs give different elements, the stored one is shared, and a newly started core disagrees.
- **Check:** The debug mode's sampled re-run compares the bits of any body that claims determinism. The instances crate does not turn it on and drops the events that would report a false claim. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-core/src/rerun.rs::Rerun::ended (the survey of checks)
- **Not a separate requirement:** A special case of O8 (R16), stated as a fact the core relies on.
- **Doubt:** Bit for bit 'across processes' (line 296) is more than a re-run inside one process can show.
- **Note for review:** A special case of O8, stated as a fact the core relies on; not a separate requirement.


### Chunk I. Relied on by Part A but stated nowhere as a requirement (found by the hunter seat)

#### U1. every kind that uses cx.exclusive, and the author of each resource type (kernel, gmsh, solver library)

A section, or the resource type it runs on, must leave nothing in the resource that changes what a later section computes: no unreset global options or tolerances, no leftover model entities. Only things it makes and wraps with hold may stay.

> Line 515: “Bodies interact only through `cx`.”

- **Mark:** **a** answer; also b
- **Why that mark:** Plain interpreter: kind B's answer depends on whether kind A's section ran before it on the same kernel, that is on the order of demands and on another kind's side effect: a. Also b: the result is stored under B's key and found from then on. The story holds against the source: resource.rs keeps one resource on one thread 'for the core's whole life' and resets nothing between sections. The contract is not wholly silent. O6 covers state attached to a result ('including through a kernel'), and line 344 ('A kernel operation is if the kernel is') with the PRD's open item on kernel repeatability treats the effect as B's false claim of determinism (O8). What no sentence does is bind the section that left the state, or the author of the resource type.
- **What it is for:** A kernel is one long-lived object that every section uses in turn. A section that leaves a setting changed, or objects lying about, changes what the next section computes, so answers come to depend on what ran before.
- **A breach:** Mesh kind A's section sets gmsh's global Mesh.CharacteristicLengthMax to 2 and never resets it. Kind B's section on the same resource meshes assuming the default. B's answer now depends on whether A ran earlier on this core: a core that ran A first answers a coarser mesh than a fresh evaluation and stores it under B's key.
- **Check:** The order check on a fresh core exposes it for a toy kind: Turnstile answers how many sections its resource ran before its own, and is caught. Nothing checks a real kernel kind. Built: partly. Reaches kinds outside the core crate: no. Evidence: crates/reify-eval-core/tests/eval_core/sequences/order.rs::a_kind_whose_answer_depends_on_the_order_of_requests_is_caught
- **Doubt:** The crate's own test labels Turnstile 'it breaks O1', so its builders read O1 as forbidding a body to learn from what a section finds left in a resource; by O1's letter a section is 'through cx'. On that reading U1 is O1 seen from the reader's side, but a reader cannot make itself safe against another kind's leftovers. No kind in reify-eval-instances uses a resource yet.
- **Note for review:** Needs a sentence: nothing says who is bound when one kind's section changes what another's computes: the section that leaves the state, the section that relies on it, or the resource type (which could reset between sections).

#### U2. any kind that declares children with constants; every view-opening kind (solves included); any kind that returns Failure::Described

Where a kind hands the core a value with a hash it computes itself, the hash must cover everything a reader can see of that value. This covers a constant bound in a declaration (Input::of in Binding::Constant, via cx.child or declares), an outcome it supposes in a view (Substitution of Input::of), and a failure description (Description::of). The supposed outcome must also be of the type the supposed place's readers expect.

> Line 112: “`content` covers everything a reader can see of the result.”

- **Mark:** **b** store
- **Why that mark:** Checked in source. Input::of(value, content) and Description::of(value, content) take the author's hash as given; their doc comments say it must cover everything a reader can see, and the contract does not. content.rs uses that hash as the content of a constant, of a supposed outcome and of a failure, and two declarations are compared by it. Plain interpreter: it runs the child with the real constant and works each trial out from scratch, so not a. With the store the story holds: a constant whose hash leaves out its magnitude keeps the child's declaration and key unchanged after an edit, and the old result is found: b. The last sub-clause (a supposed outcome is of the type its readers expect) is met by a refusal: the reader is given a failure that names both types (line 150): c for that part.
- **Changed after the critic:** The marking seat added 'also c' for the wrong-type failure. Ruling 2.3 of the sort record of 2026-12-07 lists a read at the wrong type among the errors in the design that stay meaning; it is now its own row, R75.
- **What it is for:** Besides its result, a kind hands the core other values with a hash it computed itself: a constant it gives a child, a value it supposes in a trial, the description of a failure. Each hash must cover the whole value, or the core takes two different values for one.
- **A breach:** A body declares child `hole` with a constant whose hash covers only the unit. After an edit from 4 mm to 6 mm the child's read of that constant has the same content, so the store gives the result filed for 4 mm, and the re-check of the child sees no change in its declaration. A solve that gives the trial values x=1 and x=2 the same content shares their stored trial results.
- **Check:** not surveyed (no item in the survey of checks). The check that would expose it: an edit sequence compared with a fresh evaluation, where an edit changes only the part the hash leaves out. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** Input::of is also what a host uses for a snapshot's inputs, so the same duty binds the host there. R48 (a solve supposes the content its result will give) is another requirement: that one costs reuse, this one answers.
- **Note for review:** Needs a sentence: O7 names only `content` and 'the result'; the same duty for constants, supposed outcomes and failure descriptions is written only in the crate's doc comments.

#### U3. every kind author (these functions are not the body, so O1 does not bind them)

A kind's content(out), declares(out, step) and steps(out) must depend on their arguments alone, never on globals, interners, caches, addresses or randomly seeded hashers, and must give the same result in every process and build.

> Line 106: “It learns only through `cx`.”

- **Mark:** **a** answer; also b
- **Why that mark:** O1 to O10 are headed 'Obligations on a body' (line 104); content, declares and steps are not the body and are given no cx, so no obligation's letter binds them. Plain interpreter: it asks declares and steps to find a node's children; if they consult a table filled in first-seen order, which children exist depends on the order of demands: a. It never asks for content, so a content that depends on more than the value is b: within one process it mostly costs reuse; across processes or handed-over stores (line 296: 'reaches across processes') an id from an interner means another value. The story is plausible: line 330 reports this pattern in kept code.
- **What it is for:** The small functions a kind supplies besides its body (the hash of a result, and which children a result declares) must depend on the result alone. If they look at anything else, the same result has other children or another hash on another occasion.
- **A breach:** A scope kind's declares numbers face roles from a per-process table filled in first-seen order (the pattern line 330 reports in kept code). A core that met the faces in another order binds a child to role 3 where a fresh core binds role 7, and the child's answers differ.
- **Check:** not surveyed. The order check on a fresh core would expose a declares or steps that depends on history, for the kinds it runs over; nothing exposes a content that differs between processes. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus_runner/evaluate_step.rs::every_ready_entry_answers_as_it_expects
- **Doubt:** Whether O1's 'It' is meant to cover all of a kind's code is the owner's reading to give. The core itself tags every content with a type id that is not stable across builds , so 'the same in every build' is not met by the core either.
- **Note for review:** Needs a sentence, or the heading 'Obligations on a body' widened: nothing binds a kind's content, declares and steps to depend on their arguments alone.

#### U4. kinds using cx.exclusive; authors of resource types (Release impls); every kind for content/declares/steps

A section must turn every kernel error into a returned value rather than panic. A resource type's Release::release must neither panic nor wait. content/declares/steps must not panic.

> Line 335: “and that resource is dead from then on, as after any section that panics.”

- **Mark:** **d** resources
- **Why that mark:** Checked in source. A section that panics and a release that panics are caught on the resource's thread and named (OutsideFailure::SectionPanicked, ResourceDeath::ReleasePanicked); a body that panics is caught too (BodyPanicked). Nothing is stored and no wrong answer is given, and line 334 states the consequence ('that resource is dead from then on, as after any section that panics'): for those parts the core's response is a refusal, c. What is lost is the kernel for the rest of the session: every later node that needs it stays pending. That, a release that waits, and a panic in content, declares or steps, which nothing catches (content is called from finish.rs inside the host's turn), are about stopping: d. By the plain-interpreter test no answer is at stake.
- **Changed after the critic:** The marking seat added 'also c'. A panic ends as a failure outside the inputs or a dead resource: nothing enforces 'does not panic'; the damage is contained and the kernel is lost for the session.
- **What it is for:** A panic inside a section kills that kernel for the rest of the session, and a panic in a kind's small functions is not caught at all. A kind must turn a kernel error into a returned failure and not panic.
- **A breach:** Kind A's section unwraps a failed boolean and panics on one degenerate design. The resource is dead from then on, so every later body on that kernel, for any design in the session, ends with 'resource dead' and its paths stay pending, where a fresh core answers them.
- **Check:** not surveyed. The core's tests pin its own response (a dead resource, a pending path); nothing checks that a kind does not panic. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** 'Turn every kernel error into a returned value' must respect R23: a stored failure for a fault of the design, the outside channel for a fault of the moment.
- **Note for review:** Partly stated already (line 334 says what a section's panic costs). Open: a panic in content, declares or steps is not caught by the core today; whether that is the core's to fix or a rule on kinds is the kind of choice this list exists to keep Leo's.

#### U5. kinds whose values declare children (scopes, collections, instances)

A kind's steps(out) must yield every step for which declares(out, step) gives a declaration, no other step, and none twice.

> Line 97: “fn steps(out: &Self::Out) -> impl Iterator<Item = Step>;”

- **Mark:** **a** answer
- **Why that mark:** Checked in source. kind.rs's doc comment on steps states the rule ('exactly those `declares` gives a declaration for and no other, each once, in a fixed order'); the contract shows only the signature (line 97). The core's one use of steps is the children-per-node limit (limit_check.rs::declares_more_than, whose comment says 'A kind's steps are distinct'). That limit is part of the answer (line 426: 'a failure at that path'), and even the plain interpreter can count a result's children only through steps, so a steps that repeats or omits makes its answer differ from what the snapshot's setting means: a. The wrong answer is the same on every core, so the comparison with a fresh evaluation does not see it.
- **What it is for:** A kind lists the children of a result in one function and describes each in another. The core counts children by the list to apply the limit a design sets; if the list repeats or leaves out a child, the limit fails designs it should pass or passes designs it should fail.
- **A breach:** A collection's steps yields element [0] twice, or leaves out elements that declares still answers. The core's children-per-node check counts through steps, so the node fails 'too many children' below the limit, or passes with more children than the snapshot's setting allows.
- **Check:** The core checks nothing (the survey of checks, parts 2 and 3). reify-eval-instances has a test helper that asserts, for sample values of its kinds, that every listed step has a declaration and none repeats; it cannot see a child left off the list. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/src/test_support.rs::declared_steps
- **Doubt:** The instance kinds also walk their own steps (collections, summaries); whether a child left off the list then goes unchecked by `check` was not traced.
- **Note for review:** Needs a sentence: like VERSION, the rule is written only in a comment in the crate, and an answer (the children limit) rests on it.

#### U6. the expression evaluator's adapter

The expression evaluator's adapter must not request a ref that a pass reached only because a missing answer read as undef. A branch or function that took the undef path must not leave a recorded read the design does not make.

> Line 177: “A pass that met a missing answer declares no child, so nothing is ever made from a stand-in value.”

- **Mark:** **layer**; also cost
- **Why that mark:** the searching seat's own account says a breach is the same on a fresh and an incremental core, so G0 is not at stake and the core needs nothing here. What is at stake is which reads an expression makes, which decides whether a design has a cycle ('A cycle is a fact about the design in a state', line 438). That is the language's meaning, carried out by the adapter: meaning; also cost (work nothing needs, G3). Checked against the built adapter: it does not do what the story supposes. Its stand-in for 'not here yet' is absorbing, 'including a determinacy test', and no arm of an `if` or a `match` is walked unless its condition takes it (adapter/rounds.rs, 'rule A'; corpus entry determined-of-stand-in-declares-once). So the built adapter meets the searching seat's requirement, and the text that would allow the breach is the contract's own: 'a missing cell reads as `undef`, the same as a real `undef`' (line 176).
- **What it is for:** While some of its inputs are not there yet, an expression is run with stand-ins. It must not follow a branch only because of a stand-in and then ask for things the real design never reads: that wastes work and can report a cycle the design does not have.
- **A breach:** In `is_defined(x) ? x.w : y.w` the first pass sees x missing (as undef) and meets y.w, which the adapter notes and waits for. If y.w reads this cell the waits form a ring and the cell answers 'cycle', though the design has x defined and no ring.
- **Check:** The adapter's corpus has the case: a determinacy test of a stand-in gives the stand-in, and the constructor call behind it is declared once, with the final value. Built: partly. Reaches kinds outside the core crate: partly. Evidence: crates/reify-eval-instances/tests/corpus/evaluator-reads/determined-of-stand-in-declares-once.toml
- **Doubt:** The story does not hold of the built adapter; it holds of the adapter as line 176 words it. Both operands of `and` and `or` and every element of a quantifier are read by a recorded design decision, so a ring through an operand that could not change the answer is a cycle on purpose; that is not this breach.
- **Note for review:** Line 176 says a missing cell reads 'the same as a real `undef`', while the built adapter gives a stand-in that even a determinacy test cannot see. The contract's sentence and the built rule differ, and the searching seat's requirement is the built rule.

#### U7. kinds using cx.exclusive on resources needing explicit release (gmsh model entities, solver workspaces)

A section must release, before it returns, every thing it made inside the resource that it does not wrap with hold and keep.

> Line 115: “What it makes inside a resource and keeps, it wraps”

- **Mark:** **d** resources
- **Why that mark:** Memory in the resource: what a section makes, does not wrap and does not free stays for the session. By itself no answer is at stake: d. Where the leftovers also change what later sections compute, that is U1. O10 covers only what is kept. Line 338 shows the contract cares about this growth ('Without it memory grows for the whole session') but speaks of what kernels offer, not of what a section must do.
- **What it is for:** Scratch objects a section builds inside a kernel and does not keep must be freed before the section ends. The core knows only of things that were wrapped, so nothing else will ever free them.
- **A breach:** A section builds intermediate gmsh entities to mesh a shape, wraps only the final mesh, and leaves the rest in the gmsh model. Memory grows with every run for the whole session.
- **Check:** not surveyed. The core counts only wrapped things, so it cannot see these; a measurement of the kernel's own memory over many runs would. Built: no. Reaches kinds outside the core crate: no. Evidence: none
- **Doubt:** For a kernel whose objects free themselves when dropped this is automatic; it bites for a kernel with one global model, such as gmsh.
- **Note for review:** Needs at most one sentence, and the same sentence would cover U1: a section leaves in its resource only what it wraps.

#### U8. every kind

A body has no effect other than its result, the children it declares and what it wraps in a resource: no log, file, global sink or message that another party relies on.

> Line 515: “Bodies interact only through `cx`.”

- **Mark:** **b** store
- **Changed after the critic:** Row added after the critic's review.
- **What it is for:** A stored result is found without its body running, and the core may drop a body in mid-run and run it again. So an effect outside the result happens no times, once or several times according to what is stored and what is asked for.
- **A breach:** A kind writes a line to a report file each time its body runs. With ten thousand identical bolts the file has one line; after an edit and its reversal it has none added; after a dropped run it has two for one answer. (The seat's example.)
- **Check:** None exists. Where another body reads the effect, that reader's breach is O1 (R01a) and the order check can expose it. Built: no. Reaches kinds outside the core crate: no.
- **Note for review:** Found by a marking seat and confirmed by the critic. O1 is about what a body learns; no obligation says what a body may do to the world. Line 512 is the nearest text, and R25 (diagnostics are part of a result) is the one place that says it for one thing.

## 6. How this was made, and what nobody reviewed

- Made by a team of nine seats under one lead (session `team-reify-11413-290650`): four readers of Part A by section (201 raw entries); one seat that looked only for requirements the text relies on and never states; one that read the two crates for the checks; two that wrote the marks, purposes, breaches and check fields; and one critic that read the assembled draft against the contract and the code.
- The critic disputed four contested marks, found about fifteen faults in rows, four missing requirements and three sentences wrongly left out. Its corrections are applied; each changed row says so. It did not read Parts B, D and E of the contract, most of Part C, or four files of the core's confirmation code, and it derived no row's "reaches kinds outside the core crate" value independently.
- After the critic, the lead brought the list from main `b7c3f0a143` to `e35b6afa25`: line numbers re-anchored by quote; rows R77 and R79 added; R40, R57 and the rows about what was there last time corrected for the contract and code that landed in between. No seat reviewed that pass.
- The working files (seat returns, the critic's return, the scripts that assembled the rows) are outside the repository, under `/home/leo/.claude/spawn-briefs/sitting-2026-12-13/requirements-11413-work/`.

