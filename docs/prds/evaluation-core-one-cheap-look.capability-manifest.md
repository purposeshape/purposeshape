# Evaluation core, "a costly step waits for a demanded path": capability manifest

**PRD:** `docs/prds/evaluation-core-one-cheap-look.md`. Written when the PRD was decomposed, on 2026-12-15. This file and its twin, `docs/prds/evaluation-core-one-cheap-look.capability-manifest.yaml`, which the scheduler reads, are written by one script from the same rows; change both together, never one alone.

For each leaf this lists what its signal rests on and where that comes from: on main today (a pointer to the file), from a leaf upstream of it by a dependency edge, or built by the leaf itself. A check is a pattern searched for with `git grep -E` under the paths given, or a file that must exist; it is what releases the tasks that wait on the leaf. A row marked "manual" has no mechanical check, for the reason given, and gates nothing. A check says a thing is there, not that it is right: the merge gate runs the tests. Verdict OPEN marks a row whose binding is a ruling the leaf itself obtains.

The leaf whose completion delivers the PRD's goal is γ.

## α (#12117) — The bench: every adverse design in the merge gate, before any rule changes

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| sections-started-can-be-read-by-a-test | `grep:crates/reify-eval-core/tests/eval_core/joining.rs` `grep:crates/reify-eval-core/src/counters.rs` wired: tests of the crate already read `core.counters().sections()` (those of `joining.rs` among them), which `Counters::sections` serves; it is counted at the one place a section starts for a body. Read on main 230d9f3bf2 (2026-12-15) | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| the-bench-of-adverse-designs | built here: the module `adverse_designs` of the `eval_core` test binary, with the toy kinds and every design of `docs/prds/evaluation-core-one-cheap-look.designs.md`, each pinned at what main shows with its owner's task number | PASS | file `crates/reify-eval-core/tests/eval_core/adverse_designs.rs` present |
| contract-2.4-lists-sections-started | built here: the words "sections started" in the `core.counters()` line of contract 2.4, and the sentence "A body run is a body started, whether or not it reaches its end." (entries A2 and A3 of the amendments file, approved by Leo on 2026-12-15) | PASS | pattern `^core\.counters\(\).*sections started` present under `docs/evaluation-core-contract.md` |

## β (#11524) — Which work in progress is still awaited is kept up to date; the whole passes over demanded work go

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| the-bench-this-leaf-adds-bounds-to | producer:task-12117 upstream, by a dependency edge: the designs of group E, landed asserting answers | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| the-wait-relation-says-which-work-is-still-awaited | built here: the property "a demanded path waits on this node", kept up to date by the wait relation (the plan's starting form is a child module `src/waits/demanded.rs`), with a unit test against the reach over random changes, rings included | PASS | manual: the leaf may build the property another way than the plan's starting form, so no file or symbol is fixed for it; the two checks below stand for the leaf at the dispatch gate |
| no-whole-pass-to-drop-work | built here: `Executor::awaited_work` and `Executor::drop_work_not_awaited` are removed from `crates/reify-eval-core/src/executor.rs` (both are there on main 230d9f3bf2, 2026-12-15). Accepted gap: the check sees the two definitions go, not that no other function walks the same set; the growth tests in bookkeeping steps are the behavioural cover | PASS | pattern `fn (awaited_work\|drop_work_not_awaited)\(` absent under `crates/reify-eval-core/src/executor.rs` |
| the-counter-bookkeeping-steps | built here: `Counters::bookkeeping_steps`, and the words "bookkeeping steps" in the `core.counters()` line of contract 2.4 (entries A2 and A3 of the amendments file, approved by Leo on 2026-12-15) | PASS | pattern `fn bookkeeping_steps\(` present under `crates/reify-eval-core/src/counters.rs` |

## γ (#11515) — The rule: a costly step waits for a demanded path

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| the-kept-property-the-rule-asks | producer:task-11524 upstream, by a dependency edge: the wait relation answers "does a demanded path wait on this node" | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| the-bench-this-leaf-flips | producer:task-12117 upstream, by a dependency edge: the designs pinned to this leaf, and the sectioned toy costly kinds | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| the-rule-lands-with-its-contract-text | built here: the walk re-checks the node whose turn it is and withholds a costly step from a node no demanded path waits on; the contract carries the wording Leo approved on 2026-12-15 (sentence R1 of entry A9 is what the check looks for). Behavioural cover: the designs of groups A and B of the bench and scenarios 1 to 17 and 20 to 22 of the plan | PASS | pattern `it takes a costly step only for a node a demanded path waits on` present under `docs/evaluation-core-contract.md` |
| no-design-case-for-a-deep-branch | built here: the design case `Design::PlainWithADeepBranch` is removed from `crates/reify-eval-core/tests/eval_core/snapshot_function/family.rs` (there on main 230d9f3bf2, 2026-12-15), so the family "a picker leaving an arm over a shape" is judged like any plain family. The pattern is the variant's own declaration line, so a later mention in a comment does not trip it | PASS | pattern `^[[:space:]]*PlainWithADeepBranch,` absent under `crates/reify-eval-core/tests/eval_core/snapshot_function/family.rs` |
| no-walk-is-required-to-fail-r4-and-r6 | built here: the required failure `.failing(&[Rule::R4, Rule::R6])` is removed from `crates/reify-eval-core/tests/eval_core/snapshot_function/gate.rs` (there on main 230d9f3bf2, 2026-12-15). Accepted gap: a required failure of other rules would not be seen; the gate walk itself is the behavioural cover | PASS | pattern `\.failing\(&\[Rule::R4, Rule::R6\]\)` absent under `crates/reify-eval-core/tests/eval_core/snapshot_function/gate.rs` |
| the-cheap-part-counters | built here: `Counters::cheap_parts_nobody_came_for` (in the wide reading Leo chose) and `Counters::cheap_parts_run_twice` | PASS | pattern `fn cheap_parts_run_twice\(` present under `crates/reify-eval-core/src/counters.rs` |

## δ (#12118) — A reader of a waiting node is not touched until a demanded path comes for it

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| the-rule-and-its-pinned-designs | producer:task-11515 upstream, by a dependency edge: the rule, and the designs of group C pinned at its figures | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| readers-of-a-waiting-node-held-back | built here: the designs of group C at their targets and the four designs of group F that name δ, each answering as fresh; or, if a target cannot be met with right answers, no change to `src/`, the designs re-pinned and the measurements recorded on the decision gate of leaf ζ | PASS | manual: the leaf has two stated endings, one of which changes no file of src, and the tests it flips are named by leaf α; no pattern holds for both endings |

## ε (#10926) — An untouched entry below everything unresolved is taken as it was

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| the-rule-and-the-held-back-readers | producer:task-11515 and producer:task-12118 upstream, by dependency edges: "everything unresolved" is defined over what the rule makes wait and what leaf δ holds back | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| an-untouched-entry-is-confirmed-without-reading-under-it | built here: the repair of task #10926's model, with the guards the debug mode can check. Behavioural cover: the designs marked ε in groups A and D of the bench, and scenario 19 of the plan | PASS | manual: the signal is a count on designs whose tests leaf α names, at a column the leaf's own open question decides; no pattern can be written before both are settled |

## ζ (#12119) — Decision gate: keep a body where it stood?

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| the-measurements-the-gate-shows | producer:task-11515 and producer:task-12118 upstream, by dependency edges: the cheap-part counters on the bench, and what leaf δ measured | PASS | none: the evidence is on main today, or its producer is an upstream leaf |
| the-keep-decision | built here: Leo's ruling, on those measurements, whether a body that stops at a costly step is kept where it stood. The ruling is this leaf's own work, so nothing can be measured before it | OPEN | manual: a ruling, recorded on the task and in the contract's Part C; nothing mechanical states it |

## η (#12120) — Close

| Capability | Evidence | Verdict | Check |
|---|---|---|---|
| prd-stamped-shipped | built here: the PRD's status line carries the terminal word, with the landed task ids | PASS | pattern `^\*\*Status[^A-Za-z]*SHIPPED` present under `docs/prds/evaluation-core-one-cheap-look.md` |
