# Solving on the core

**Status:** APPROVED by Leo on 2026-12-13. Authored that day by the plan session for milestone task #10610 (escalation esc-10610-1). It was decomposed the same day into 30 tasks, #11834 to #11863, with two more outside the plan (#11864, #11865) and three verification gates filed afterwards (#11880 and #11881 that day, #12000 on 2026-12-14; section 11): section 12.2 gives each leaf's task id, and section 12.5 lists what the decomposition changed. He ruled eight points for it in three dialogs; section 7 marks each decision that is his ruling, and the specification's Part 6 has his words. Two rounds of critics read drafts 1 and 2; section 17 says what they found and what changed. **Amended on 2026-12-15** with Leo's rulings on objectives: those of the design sitting of task #11678 (2026-12-13 to 2026-12-15), and eight more points he ruled in the amendment session on 2026-12-15. The amendment added nine leaves, rewrote two and cancelled one; section 18 says what changed and who reviewed it.

**Specification:** `docs/solve-specification.md` ("the specification"), which lands in the same commit as this PRD. It is provisional by Leo's ruling of 2026-12-12; its Part 6 records every ruling of his that this PRD builds, in his words. "Specification 2.1" below means section 2.1 of it. This PRD builds what the specification says and does not restate it.

**Catalogue:** `docs/prds/solve-on-the-core.corpus.md` ("the catalogue") lists every behavioural model this PRD is built under: a small `.ri` source and its expected answers by path. It lands in the same commit.

**Contract:** `docs/evaluation-core-contract.md` ("the contract"). **Instance plan:** `docs/prds/instances-on-the-core.md`. **Core plan:** `docs/prds/evaluation-core.md`. A task of another plan is cited by its number. The Greek labels in sections 10 to 13 are this PRD's own leaves.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `f973c930a7` (2026-12-13) by the seats named in section 8; re-locate at implementation time.

## 1. Goal

The node kinds that plan and run solves on the new evaluation core: step 4 of the migration outline in the core plan. Today an instance's `solves` child answers the failure `no-kind-supplied`, so on the new engine a design that writes `auto` has no answer. When this PRD closes, every kind of problem that the tracked sources solve today is solved by the new kinds, with the answers the specification gives.

No Reify surface uses the new engine until the session layer switches them all in one release (task #10551, "the switch"). So what can be observed when this lands is in the merge gate and in committed reports:

- Every catalogue entry passes in the merge gate: a `.ri` source compiled by the real compiler and evaluated by the real kinds on the real core, its answers compared by path. That includes the eleven corpus entries that have waited for a real solve and the open rows of eight more.
- The reference solver, which only tries listed candidates through the engine (and, for the default of one real unknown, values between two listed ones: 5.6, decision D15), agrees with Parts 1 and 2 of the specification on every catalogue entry it can run, or the disagreement has reached Leo and he has ruled. He rules the final text in two sittings, and the specification's status line says so.
- A committed table from a sweep over every tracked `.ri` source outside the corpus that writes an `auto`: for each unknown, the class of answer the new kinds give. A gate test holds the table, so a solve that stops answering fails the gate.
- A committed report of what solves cost, in the core's counters, fresh and after an unrelated edit.
- The contract and the language specification say what Leo ruled.

## 2. Background

Leo asked for this design on 2026-11-26. The milestone, task #10610, reached him as escalation esc-10610-1 on 2026-12-08. A design sitting from 2026-12-08 to 2026-12-12 put fourteen questions and their follow-ups to him; he ruled each or sent it to a design of its own. On 2026-12-13 he ruled seven more points for this plan and approved it. All of it is in the specification's Part 6.

Five rulings shape this plan more than the rest:

- **The order of work is his.** "let's start by nailing down the semantic specification ... Then let's design the solver (or collection of solvers) that we can be most sure is correct while it has adequate power to solve a useful number of real world problems. Then we can progressively increase the power ... and the performance ..., checking the correctness of each against simpler, slower, more reliable predecessors."
- **The specification is settled by building.** Its text and a reference solver are the first deliverables. Where they disagree on a model, the question goes to him.
- **Nesting is the meaning.** Each instance decides its own unknowns from what it is given. Unknowns of different owners are never one problem.
- **A trial accepts.** A solver may search however it likes; an answer is only ever a candidate that one trial through the engine then accepted.
- **Through trials first** (2026-12-13). One new search for real numbers, used for every part, evaluates each point by a trial; later the same search also evaluates plain formulas by its own arithmetic, as a step of speed checked against the first. Booleans, integers and enumerations are enumerated through trials. The existing solvers are not hosted: their method and their pieces for bounds and residuals are reused, their loops are not.

What stands today (section 8 has the evidence):

- The core's views are built, a view inside a view included (core task #10563), and an inner solve that is independent of the outer trial runs once (#10570).
- The instance layer gives each instance a `problem` node, which reads source only, and a `solves` child whose kind this PRD supplies (#10654, #10655, #10656, #10659). Its tests carry a small test solver that tries listed candidates in step. That solver is not the reference: it takes the first candidate that holds, has no objective, accepts by the core's "depended on the trial" flag where Leo ruled a relation read from the source, and treats all of an owner's unknowns as one group.
- The existing solvers live in `crates/reify-constraints`, which depends on no evaluation crate and holds no file of the old-core hold. The numeric one (`DimensionalSolver`) hands its loop to the `argmin` library, whose cost function cannot wait on a read. On `th` from 8 mm to 20 mm under `minimize th` it answers 14 mm, the centre (task #10497). About fifty open tasks and two programs (`docs/prds/v0_6/geometry-algebra-solver-unification.md`, `docs/prds/v0_6/solution-set-completeness.md`) work on its loop and on the discrete solver's.

**The objectives design.** Leo approved this plan with interim rules for objectives and left the real ones to a design of their own, task #11678. He ruled that design from 2026-12-13 to 2026-12-15, and on 2026-12-15 chose to amend this plan with it ("Amend the solve plan"). In outline: a container decides an unknown below it only by writing `auto` for it by path, and nothing is inherited or taken by reading; an objective inside an unknown's owner is used for it as a constraint inside counts; objectives are ranked, the user's before the used part's; the default chooses only what no used objective reads, at the middle of the widest stretch of values that fit; `auto(free)` for a value, the hidden margin for `Money` objectives and the form `cost_robustness_tradeoff` go. The specification's Part 6 ("The objectives design, 2026-12-13 to 2026-12-15" and "The amendment session, 2026-12-15") has his words. Section 5.7 says what this plan builds of them, and section 18 how the amendment was made.

## 3. Scope

In scope, in seven parts:

1. **The specification as a document, and the catalogue**, in this commit; and the two gates that bring the specification's final text to Leo.
2. **What the source says about a solve's problem:** a compiler pass, in the second output, that says which constraints an unknown can affect, where a gap can start and which unknowns can affect it, which unknowns an objective's terms tie, and how an instance's unknowns fall into groups.
3. **The kinds:** a planning node per instance, one solve per group, a decision node per unknown, a report node per solve; a cell for each term of an objective and a measure beside each constraint, which a search reads under a trial; the reasons a solve may give; the reports.
4. **The solvers,** in the order Leo ruled: the reference; searches driven through trials (discrete, real, and both in one part); then the real search's own arithmetic as a step of speed that gives the same answers; then one step of power.
5. **The scope Leo ruled must work by the switch** (specification Part 6, 2026-12-12, "That line"), row by row in section 5.12, including the two rows that wait for the geometry and compute kinds.
6. **The documents:** the contract's sections 8 and 9, the language specification, and the instance plan's sections 5.6 and 5.7.
7. **Objectives, as Leo ruled them** (section 5.7): who decides an unknown (a claim by path); which objectives a solve uses and their order; the default; the reports on an objective that reaches below; the forms refused (`auto(free)` for a value, and `cost_robustness_tradeoff`); the front half of the path form (the grammar, the GUI's grammar mirror and the syntax tree); and the dated list of tracked sources the rulings change, for the switch.

Not in scope, with the seam to each in section 9:

- **The old engine's half of the path form** (task #8061: its resolution in the old compiler, and geometry overrides).
- **A claim in a call's arguments** (`Mid(leaf.t: auto)`), and **a claim through a collection**: one decision task holds both questions (section 11).
- **Loop solving.** A loop between solves answers "cycle". A decision task is filed (section 11).
- **Keeping a nested solve across edits** (core task #10894) and **starting from last time's answer** (core task #10572). Both are steps of speed in the core.
- **The geometry and compute kinds themselves** (task #10611). Two leaves of this PRD wait for them.
- **Any surface:** the command line, the language server, the GUI, the agent tools, and where a setting is written (`reify.toml`, a pragma). They are the session layer's (task #10551).
- **Type arguments written `auto`.** The compiler resolves them. The type-argument form `Bearing<auto(free): Seal>` and the placement form `at auto(free)` stay as they are (Leo, 2026-12-15, "Keep both as they are"): only the value form is refused. The placement is leaf φ's.
- **The existing numeric and discrete solvers' own loops** (`DimensionalSolver`'s, `CpSatSolver`'s, `mixed_solve`'s) and the sketch solver. The new engine calls none of them. What becomes of them and of the open work on them is the decision task's (section 11). The pose solver is the exception: leaf φ hosts it (decision D4).
- **Any file of the old evaluation orchestration.** The held list is `docs/notes/old-evaluation-core-hold.toml`. No task of this PRD edits a file on it, and no task of this PRD changes what the old engine computes (section 12.1, rule 4).

## 4. Who consumes this

`/prd`'s first gate asks that every mechanism name a consumer: another PRD, or a surface a user can observe. Until the switch no surface runs these kinds. The core plan and the instance plan met the same gate, and Leo ruled the basis each time (core plan decision D1, instance plan decision D1). This PRD asks for the same basis (decision D1 here), with one addition:

1. **Within this PRD every mechanism is consumed by the corpus.** A catalogue entry is real `.ri` source, compiled by the real compiler and evaluated by the real kinds through a small host, its answers compared by path. That is a fixture that exercises the new path and runs in the merge gate.
2. **The sweep is a second consumer that no stand-in can satisfy.** It runs the new kinds over every tracked source that solves today. The core plan's lesson was that five items of the contract stayed unbuilt because its only consumers were stand-ins and no stand-in needed them. The sweep is real designs, and section 13 walks the specification item by item to the leaf that builds each.
3. **Each mechanism's later consumer is a filed task**, and this PRD's close leaf becomes a dependency of the program's capstone, task #10552, which the switch waits on.

| Mechanism | Specification | Consumer in this PRD | Later consumer |
|---|---|---|---|
| Which constraints count; what ties unknowns; groups (a compiler pass) | 1 | the planning node and every solve, through the corpus | the verification gate #10955; the session layer's explanations (#10551) |
| Where a gap can start (the same pass) | 1, 2.1 | the acceptance of a candidate, through the corpus | the same |
| A cell for each term of an objective; a measure beside each constraint | 2.2, 2.6 | the reference's comparison; every real search | a constraint's margin and an objective's value on a surface (#10551) |
| The planning node, the solve of a group, the decision node, the report node | 2.3, 2.4 | the corpus; the sweep | every surface (#10551) |
| The reference solver | 2, 4 | the corpus; the cross-check of every search on problems whose candidates can all be listed | the verification gate #10955 |
| The reasons a solve may give, and the reports | 2.3, 2.5, 2.7 | the corpus | `check`, `build` and the GUI's panels (#10551); the verification gate #10957 |
| A part's plain formulas as one problem | Part 3 | the discrete search's domains (κ₂); the real search's ranges and refutation (λ); the real search's own arithmetic (ο) | the same solvers on every surface |
| The searches through trials | Part 3 | the corpus; the sweep | every surface |
| The real search's own arithmetic | Parts 3, 4 | the sweep, whose table must not change; the cost report | every surface |
| Solver settings as snapshot inputs | Part 6, 2026-12-12 | the corpus (`[settings]`) | `reify.toml` and pragmas (#10551) |
| Cancelling; progress | Part 6, 2026-12-12 | scenario tests through the core's host interface | the GUI's solver-progress overlay (#10551) |
| The cost report | | `docs/notes/solve-cost-report.md` | core task #10894, which waits on it |
| An argument written by path, and a claim by path (2026-12-15) | 1 "Unknown", 2.8 | the catalogue's Part 6 (`plain-value-by-path`, `claim-by-path-lets-a-container-decide-at-any-depth` and the rest); the sweep, once the whole-model examples carry their claim lines | every surface (#10551); the real use the rulings name: a whole-assembly objective over the parts' own thicknesses under an assembly-level limit |
| Ranks, and the record of them | 2.2 "Second", 2.3 "Decided" | the catalogue's Part 7; the sweep | the session layer's "which objective governs this `auto`" (#10551); the same real use |
| The default's stretch search, and the rooms search | 2.2 "Third" | the catalogue's Part 9; the sweep (`AutoFreeMulti`, `examples/integration_corner_cases.ri`) | every surface (#10551) |
| The two refusals: `auto(free)` for a value, `cost_robustness_tradeoff` | 2.3 | the entries `free-auto-on-a-value-is-a-compile-error` and `cost-robustness-tradeoff-is-not-accepted`; the sweep's class "changes at the switch, by a ruling" | `check` and the language server at the switch (#10551) |
| The compile error "can choose nothing", the warning, and the hint on a violated constraint | 2.8 | the catalogue's Part 8 | `check`, the language server and the GUI's diagnostics (#10551); the same real use |
| The dated list of tracked sources the rulings change | Part 3, "power" | the sweep (leaf ρ's class "changes at the switch, by a ruling") | task #10551, which changes them at the switch |

## 5. Sketch of approach

### 5.1 Where the code lives

A new crate, `reify-eval-solve`, holds the kinds, the searches' drivers and what chooses among candidates. It depends on `reify-eval-core`, on `reify-eval-instances` through a public seam that leaf β adds, on `reify-eval-source`, `reify-expr`, `reify-ir` and `reify-core`, and on `reify-constraints`. The instance crate does not depend on it.

The seam is larger than a list of types. The instance layer's test solver walks an instance under a trial with about fifteen items that only that crate can name (its `core_seam::Trial`, the steps of forall blocks, the list of made instances, the guards, the verdict's states). How an instance is laid out is the instance crate's knowledge and stays there. What a solve kind gets from that crate, each built by the leaf named, is:

- the types of `problem`, with the relations of 5.3 (γ₁, γ₂);
- **the walk under a trial** (β, widened by γ₂). The test solver's walk answers one yes or no, stops at the first read that fails, and judges by the core's "depended" flag. The public walk is driven by the relation of 5.3: it reads every constraint that counts for the given unknowns and visits every instance the relation names, an instance a `let` makes that no constraint reads included. For each constraint it gives the relation's own name for it, its state, its measure, and its cause **followed through the trial** to the places where the gap starts: a verdict's own cause is one hop, the cells its unit read, and a gap behind a `let` starts further back. It also reads the decision node of each unknown below, so that an inner "none found" can be told from an inner "no value fits";
- a trial that can suppose an undefined cell, with a cause that says the unknown is not assigned in this trial (β);
- what a body reads before its first trial: where an unknown's cell, its decision node and `problem` sit, the reading of a guard, and the names of the bindings the walk's refs assume (β);
- `Decision`, the closed list of reasons of 5.8, and the data that a planning node, a solve and a report node answer, so that the unknown's cell, the summary and the host's answers by path can name them (β);
- a setter for the kind of `solves`, and registration of kinds and of a resource on the host (β);
- a cell for each term of an objective, and a measure beside each constraint (ε₁, section 5.6);
- a part's plain formulas as one problem (κ₁, section 5.6).

**As built (β, #11835, 2026-12-17).** The items this list marks β are the instance crate's public face, and nothing of how an instance is laid out crosses it (D2).

- *Before the first trial* (`before_trial`). `problem` reads the body's own instance's `problem` and gives it as an `OwnProblem`, which nothing else makes. `given` reads, in one request, the cells of the arguments its constraints read, but not those of its own unknowns, and the names of its braces' writer, at the writer. `presence` says whether an unknown is the body's own: `Presence::Own`, `NotOwn`, `Undetermined` (the first undefined guard, a `GuardName`, and its class) or `Failed`, reading its guards outermost first and then the guard it is given under. `BINDINGS` names the two bindings of a solve's declaration, `instance` and `writer`, that every ref of these reads and of the walk is relative to. Each gives facts, never an answer. A read that failed is a `ReadFailed` naming its ref, which the body's own `core_seam` turns into its answer (rule 9). `ReadFailed::blocked()` gives the failure "blocked" (5.8) naming what failed by its typed steps below the instance, a given argument's cell or a guard's. It gives none for the instance's own problem or a name read at the writer, which no typed step below the instance names; the body then answers the core's blocked-by at the ref.
- *The trial, as Leo ruled on 2026-12-15* (esc-11425-3, contract O18). `Trial` is public and lives in `trial_walk`. Its field is private to that module, so its one constructor, `Trial::supposing(cx, pairs)`, is the only way any code, in the crate or outside it, makes one. It takes pairs of an `OwnUnknown` and a `Supposed`, never a place. The view itself is opened by the crate-private primitive `core_seam::suppose`, because rule 8 keeps the core's `View` in `core_seam`; nothing of the public seam takes that primitive's view. An `OwnUnknown` comes only from the body's own `OwnProblem` (`OwnProblem::unknowns`), and the constructor makes each cell's ref from the unknown's step below the body's own instance. It panics on an unknown supposed twice, and on a decided value that is undefined. Each supposed content is `Supposed::cell_result`, which for a decision is `Decision::cell_result`, the function the unknown's cell answers with. So a trial can suppose neither a place that is not one of its own unknowns nor a content its cell would not hold, and the scenario-K1 check of leaf ε₂ (#11840) remains a test-time backstop, not the only guard.
- *Not assigned in a trial.* `Supposed::NotAssigned` supposes an unknown undefined with the new cause `Cause::NotAssignedInTrial`, of class other: an unknown of another part of its solve's group (5.5, step 4).
- *The walk* (`trial_walk::walk(trial, owner, stop_at)`). It reads what the test solver's walk read (instance plan 5.6): what the owner's `problem` lists, and what each instance it finds lists. It records each read as a `Reading`: a constraint's verdict (`VerdictSeen`: its `ConstraintName`; its state, `Seen`, with an undetermined verdict's own cause, one hop, as the opaque `VerdictCause`, which shows equality alone, so the core refs it holds stay the crate's and `Cause` stays crate-private (D2); whether it depended on the trial; and a `measure`, none until ε₁, #11838), or a read that finds what to read next (`StructureSeen`). It shows each reading to the caller's `stop_at`, which alone decides whether the walk goes on: the walk never stops of itself at a read that fails. `Walked` gives the readings, and whether `stop_at` stopped it. The decisions of the unknowns of each instance visited below the owner are read only when asked (`trial_walk::inner_decisions`), so a caller that does not ask runs no inner solve. With a `stop_at` that stops at what the test solver rejects, the walk makes exactly the reads the test solver's own walk made, in the same order, and the corpus runner's counts of solve body runs rest on that. Reading by the relation of 5.3, and following a cause through the trial past its first hop, are γ₂'s widening.
- *The data a solve's nodes answer.*
  - `decision.rs`: `Decision`, either decided (`Decided`: a defined value and its notes, of which the only one is `Note::StrictBound`) or not decided with a `Reason`; and `Supposed`.
  - `solve_reason.rs`: the closed list as β builds it: `NoValueFits` (the constraints that turned a candidate down, and an inner solve's unknown and reason), `NotUnique`, `NoneFound` (what stopped it, `StoppedBy`, and the tie) and `PresenceUndetermined` (its `GuardName` and the class). `settled_by`, the reasons "objectives conflict" and "objective undetermined", and a part's ranks are ζ's to add, as 5.8 says.
  - `solve_failure.rs`: `SolveFailure`, `Blocked` or `NotBuiltYet` with its `UnbuiltSolve` kind, from which `task()` derives the owning task, so one place says who owns each kind. `UnbuiltSolve::text` spells the three kinds the corpus pins as the corpus does. The others are provisional until a row pins them, and leaf δ (#11839), which compares a pinned `kind`, reads it. "Cycle" stays the core's failure, which a body cannot answer.
  - `solve_results.rs`: the planning node's `Planning` (its `Group`s), the solve's `SolveResult`, and the report node's `SolveReport` and `LoopReport`. `LoopReport` names its places by typed steps below the instance that wrote the arguments, a root of its own.
  - `constraint_name.rs`: `ConstraintName`, `UnknownName` and `GuardName`, opaque names below the owner that show only their typed steps. The one rule for names: a place below the owner takes one of these types, and a place below any other root is typed steps whose field's doc names that root.
  - The host answers each by path: `HostAnswer::Decision`, `Planning`, `Solve` and `Report`, and `AnswerFailure::Solve`.
- *The host's seams.* `MemberKinds::with_solves(kind)` names the kind at every instance's `solves`. `Registration` gives the host kinds (`kind::<K>()`) and resources (`resource(make)`) from outside the crate, taken by `Host::with_registration` and `Host::debugging_with`. `SnapshotInputs`, with `Host::load_with_inputs`, loads a program with inputs beside its own, such as a solve's candidates or settings. A body of reify-eval-solve reads such an input through a `Binding::Input` in a declaration it builds, so leaves ε₂ and ι edit nothing in the instance crate to add one.
- *An unknown answers its solve's own failure.* Where its decision answered a `SolveFailure`, blocked or not built yet, the unknown's cell answers that failure as its own, as it already answered a cycle (`core_seam::optional_sharing_solve_failure`). Any other failure, such as no kind supplied at `solves` (the instance plan's S7, scenario I1), still blocks it. So with this crate's kind at `solves`, an unknown answers "not built yet" naming ε₂ (#11840), and what reads it is blocked.
- *The crate.* `reify-eval-solve` depends on the crates the first paragraph names, and on `workspace-feature-union`. It has no dev-dependency and no feature, and sits in the `engine` stratum of `scripts/crate-strata.json`. Its `core_seam.rs` is the only file of it that builds what a body returns (rule 9). As β builds it, it holds one kind, `SolvesKind` (`solve.solves`) at `solves`, whose `Out` is `Planning`. It reads nothing and answers `NotBuiltYet { Solve }`, naming ε₂ (#11840). `kinds(Registration)` and `with_solves(MemberKinds)` register it. The instance crate takes the dev-dependency on it, and its corpus runner registers these kinds. Scenarios I1 and I6 and `solve_kind_answers_not_built_yet` are in `tests/corpus_runner/solve_seam_scenarios.rs`, and the runner now compares a bare `not-built-yet`. I6 does not evaluate its entries a second time, since the main corpus test evaluates every ready run. It checks that no ready entry the test solver answers drops out while its words are built, and that each has a row with a path, so the main test evaluates it. The test solver reads and walks through this seam alone. Its reasons are approximate where 5.8's list has none that fits (the header of `test_solver/solve.rs`). The seam's own unit tests run on kinds of their own (`src/solve_probe.rs`), not on the test solver, so ε₃ (#11841) deletes the test solver without touching them.
- *Section 15, question 3.* `scripts/workspace-feature-union.py check` did not object to the dev-dependency cycle, so the fallback runner target was not built.

Everything about choosing is the new crate's: the planning node, parts, what fits, the searches, which terms a part is compared by, the report. The corpus and its runner stay in `crates/reify-eval-instances/tests/`; that crate takes a dev-dependency on the new crate so that the runner's host can register the solve kinds. Cargo allows a cycle through a dev-dependency (the instance crate already dev-depends on itself), and `scripts/assert-crate-strata.py` does not count dev-dependencies.

The compiler pass of 5.3 is in `reify-eval-source`, beside `can_read.rs` and `table_reads.rs`, which it extends. The stepped real search of 5.6 is in `reify-constraints`, beside the pieces of the numeric solver it reuses; those pieces are private today, and leaf κ₁ makes public the ones named there. Decision D2 gives the reasons and the alternative.

**What the objectives rulings add** (2026-12-15). The second output (`crates/reify-eval-source`) gains its first warnings, through a channel it does not have today, and modules of its own: the refusals of `auto(free)` for a value and of `cost_robustness_tradeoff`, beside `auto_placement.rs::rejections` (leaf ψ₁); an argument written by path, resolved hop by hop over the member tables (ψ₃, ψ₄); and the reports on an objective that reaches below, over leaf γ₁'s relations (ψ₅). Their codes go in `crates/reify-core/src/diagnostics.rs`, each documented "Origin: the second output". The instance crate carries a path argument to the parameter it names and lists a claimed unknown at its writer (ψ₃, ψ₄). The grammar (`tree-sitter-reify/grammar.js`), the GUI's grammar mirror (`gui/src/editor/reify.grammar`) and the syntax tree (`crates/reify-ast/src/decl.rs`, lowered by `crates/reify-syntax/src/ts_parser.rs`) gain a dotted path as the name of an assignment in a sub's braces (ψ₂); the old compiler (`crates/reify-compiler/src/entity.rs`) answers a path of two or more hops with a coded error, "not supported on this engine yet". Nothing else of the old compiler or the old engine changes (decision D14).

### 5.2 The specification, and how it becomes final

The specification lands with this PRD, marked provisional. Leaves γ₁ to η build Parts 1 and 2 under the catalogue. Section 6 says what a leaf does when the text and what it builds disagree on a model: the entry goes on the list of disputed entries with an escalation to Leo, and the leaf goes on.

Two gates bring the text to Leo. **θ₁** dispatches when the reference agrees with Parts 1 and 2 on every entry it can run. It brings him those parts, every disagreement that was found and how each was settled, and the points of Part 5 that the reference tests. **θ₂** dispatches when the searches and the sweep exist. It brings him Parts 3 and 4, the rest of Part 5, and what the searches disputed. Each gate waits, by dependency edges, on the leaves named in 12.2; an entry of this PRD on the disputed list is an open escalation of the leaf that disputed it, and the gate's text tells Leo of each. Until a gate is ruled, a later leaf builds under the provisional text and the catalogue.

### 5.3 What the source says

The instance layer's `problem` node (`problem_node.rs::ProblemKind`) lists an instance's unknowns, constraints, objectives, children as data, and what its constraints read from outside, as one union. The second output already records, for each constraint that gives a verdict, what it can read (`table_reads.rs::TableReads::constraints`, built by `can_read.rs::record`), to the first step of a path. Nothing relates an unknown to a constraint, and `problem` does not carry the per-constraint reads. Two leaves add that, from the source alone, and `problem` carries it.

Leaf γ₁:

- **Counts.** For each unknown a table lists, the constraints inside the instance that it can affect: by their expression; by whether they exist (a guard, a count, a branch); or through another unknown they read, by whatever that unknown's own solve is given. It is composed down the tree at each written instance: an unknown that reaches an argument reaches whatever that parameter reaches inside the child. It is precise to a member of a written instance, so that `self.d.w` and `self.d.t` differ. Where a unit of source may make instances through a function value, everything that unit reads counts (the instance plan's rule B, `Unit::may_make_instances`); through a named function the pass reads the function's body, so an inline call and a wrapped one answer alike, as the entry `made-instances/inline-or-wrapped-constructor-same-answer` already requires.
- **What ties unknowns.** The terms of each objective, by the definition of terms in specification 2.6 (a constant factor distributed over a sum, ruled 2026-12-15), looked through the instance's `let`s; and which unknowns can affect each term. One function splits an objective into its terms, and leaf ε₁ uses the same function.
- **What an objective reads directly.** For each objective, the unknowns that can affect it otherwise than through the answer of another solve (specification 1, "Reads directly"). The default reads it (an unknown so read is never the default's) and so do the reports of leaf ψ₅.
- **Groups.** From the two relations above, with every guard and count taken as "present if": the unknowns of the instance fall into groups, and an unknown whose presence another unknown of its own group can affect is marked, because that kind of problem answers "not built yet" at first (5.12).
- **How each `auto` is written.** Whether a placement is written `auto(free)` (`at auto(free)`), which leaf φ reads: the second output drops that today, and `problem` has nowhere to carry it. A value written `auto(free)` is refused (leaf ψ₁) and a type argument is the compiler's, so the mark is carried for a placement only (Leo, 2026-12-15, "Keep both as they are"). A parameter written inside an `auto` (two placements write `auto(seed = ...)`) is carried as data; no search of this plan reads it but leaf φ's.
- **What a written argument reads of another instance's unknown.** For each argument a table writes, and each of the writer's names a braces constraint reads, the unknowns it reads: of the table's own instance, or of an instance below it. The report for a loop needs it (5.8).
- **Through a path.** Once leaf ψ₄ lands, every relation above follows an unknown claimed by path down its path to the constraints and objectives of the leaf it names and of the definitions in between; ψ₄ extends them.

Leaf γ₂:

- **Where a gap can start.** For each place of the table at which an undetermined verdict's cause can lie (a parameter, a cell, an element read by index, a division, an unknown), which unknowns can affect it.
- **Following a cause.** The walk follows an undetermined verdict's cause through the trial, cell by cell, to those places, and a solve asks the relation whether one of its part's unknowns can affect one of them (specification 2.1). On the `Bracket` written with `let stress = load / (t * 20mm)` and `constraint stress <= 200MPa`, the verdict's own cause is the cell `stress`, which `t` can affect; the gap starts at `load`, which it cannot, and that is what decides (entry `gap-cause-followed-through-let`).

Whether the reach from an unknown to a constraint passes only through cells of plain formulas is worked out by leaf κ₁, which is the first leaf to use it (5.6).

The exact pass is settled by building it under the models, as Leo agreed for the instance plan's seven rules. What is fixed: it reads declarations and source only, never a value; it is the one relation for planning, for accepting a candidate and for following a cause; and where it cannot tell, the constraint counts.

### 5.4 The nodes

Contract section 8 places a solve at `scope / solves / [group]` and says that a scope's own result does not read its planning nodes. As built, an unknown's cell reads its decision at its own step below its instance's `solves` (`unknown.rs::UnknownKind`). So:

- **`solves` is the planning node.** It reads its instance's `problem` and nothing else. Its result is the groups. It declares, for each group, a **solve** named by the group's first unknown and a **report node** beside it, and for each unknown a **decision node** at the step the unknown's cell already reads.
- **A decision node** reads its group's solve and takes its unknown's part: a `Decision` (`decision.rs`), decided with a value or not decided with a reason.
- **A solve** is 5.5.
- **A report node** reads its solve and answers the solve's report. Where the solve answered "cycle" it builds the report for a loop (5.8). It is off the ring, which a solve on a ring cannot be.
- **A group of a kind not built** has no search: its solve answers the failure "not built yet" with the kind and the owning task. No objective is refused (decision D5 is withdrawn), so no solve is declared for an objective alone.
- **Several tied unknowns.** A part with two or more real unknowns that the default must choose and that the `==` comparison and the objectives do not each pin (5.7) answers the failure "not built yet" naming leaf μ₂, until that leaf lands. Leo ruled that such a part answers that failure (2026-12-14, "Rooms, confirmed when built"). A failure is the solve's, so it covers every part of the solve's group (specification 2.7, PROPOSED): until μ₂ lands, a group that holds such a part answers nothing for its other parts either. That is the cost of the failure he ruled, and it is said here so that a leaf does not narrow it to the part.

An instance with no unknown and no objective runs no planning node, as today (the two assertions of `tests/instance_cost` hold unchanged). The summary reads the planning node of an instance that writes an unknown or an objective.

A solve supposes only the cells of its own group's unknowns. Each reads its decision node, which reads the solve, so each takes the solve's answer, which is the requirement of contract section 6 ("A solve supposes only the places that take its answer"). The test solver as built declares its decision nodes from the solve's own result; whether a decision node declared by the planning node keeps every ring answer the corpus pins can first be seen when a solve runs, and is settled by leaf ε₂ (section 16).

### 5.5 How a solve runs

One body, the same for every search (the code-quality heuristics "clear invariants informatively, redundantly, uniformly enforced" and "single point of truth": the rule that only a trial accepts lives in one place).

1. **Before the first trial.** The body reads its settings (5.10), its instance's `problem`, the cell of each thing it is given (specification 1, "Given"), the guards of its unknowns, and the guards of the links that no unknown of its group can affect. After its first `Cx::suppose` the core refuses a plain read (`Failure::ReadOutsideView`), so everything a ruling says is read "before the first trial" is read here. A failure among these reads blocks the solve. A cycle among them is the solve's own cycle. An unknown whose guard is false is left out; one whose guard is undefined has no decision, with that reason.
2. **Parts.** With the links that are absent left out, the group's present unknowns fall into parts (specification 1). Each part is answered on its own, so one part with no answer does not take another with it.
3. **Search.** The part is handed to the search its unknowns call for (5.6). A search proposes: a candidate it claims is best; or two candidates it claims are equally good; or that no value fits, with what shows it; or that it stopped, with what stopped it and its best point. Where the part uses written objectives, "best" is rank by rank (5.7): the search proposes for the first rank, then, among candidates with exactly that rank's values, for the next, and so on, and then the default where it applies. A rank that cannot compare is a proposal too, with the candidates that show it. Each such claim is the search's own; only a trial accepts.
4. **Trials.** Every trial supposes every present unknown of the group, because each of their cells reads this solve: the part's unknowns at the candidate, the other parts' unknowns as undefined with a cause that says they are not assigned in this trial. No present link reaches two parts, so that changes nothing a counting constraint of the part shows.
5. **Acceptance.** Every proposed candidate is tried once. One module judges the trial by specification 2.1, with the relations of 5.3. Each constraint that counts is one of five things: absent; satisfied; left out; one that turns the candidate down; or one that shows nothing, because a solve inside answered "none found" or a failure for something it reads. A candidate turned down is never an answer; the search is told and goes on. A trial that shows nothing is neither: unless the answer can be settled without that candidate, the solve answers "none found", or the same failure, and names the inner solve. Where a counting constraint or its guard answers a failure for a cause no unknown of the part can affect, the solve answers the failure "blocked" and names it (decision D10). Where a search stopped with nothing, the body runs one trial at its best point, so that the report's states and causes are the language's own. The acceptance module is unchanged by the ranks: it judges whether a candidate fits and never ranks one.
6. **The result** gives each unknown of the group its decision or its reason (5.8), and each part's ranks with what each did. An unknown that a rank which cannot compare leaves open has the reason "objectives conflict" or "objective undetermined"; an unknown that an earlier rank settled keeps its value. Before it answers, the body runs one last trial that supposes every unknown of the group with exactly the content its cell will hold: a decided value, or undefined with its reason. That trial is for the final state to find its work (contract section 6). It is judged only for the parts all of whose unknowns are decided, where it must agree with the part's own accepting trial; a disagreement is a defect, and the solve then answers "none found" for that part and names it.

A body claims its result deterministic when every trial read only deterministic results. Every search starts from points derived from what the body read before its first trial, never from a current or a previous value, so the claim holds wherever trials read only expressions (contract 5.6).

### 5.6 The searches, in the order Leo ruled

Each step is checked against the steps before it. Specification Part 4 says what can be checked exactly and what can only be tested.

**What a search reads under a trial** (leaf ε₁). Two things a search needs are not nodes today. An objective is listed as data and nothing evaluates one; a term of a sum behind a `let` is a piece of another cell's expression. And a verdict is a state: it does not say how far a comparison is from holding, which a real search needs for its cost and for how close an `==` is, and the default's search needs to find where a stretch ends. Leaf ε₁ adds both as nodes, so that under a trial the engine evaluates them like anything else:

- the second output gives each term of each objective a unit of its own, the terms being those leaf γ₁'s function gives; the instance declares a cell for each term. A solve reads a term's cell through its trial, in whichever instance inside the owner wrote it (specification 2.2, "Used"). So `post` is minimised by its own term though `total` is undefined (specification 2.6);
- the second output gives each constraint that gives a verdict a second unit, its expression looked through the instance's `let`s down to its comparisons; the instance declares a **measure** node beside the constraint, which answers, for each comparison, the two sides' difference, with the connectives between them. A constraint that is no combination of numeric comparisons has no measure, and a search then has only its state.

The verdict is unchanged: a state with no measured value, as the instance plan's 5.4 has it. Nothing that reads a verdict reads a measure, and a measure is evaluated only when a solve asks for it (decision D9). So during a search through trials nothing but the engine evaluates a design.

Since the rulings of 2026-12-14 the default ranks by no slack, so no ranking reads a measure. The measure has four uses: a real search's cost under a written objective; how close an `==` is; moving a proposal that an inequality turns down to the nearest point that fits; and finding where a stretch of the default ends, since a change of sign of one comparison's measure between two scan points brackets an end, which the fit verdict alone cannot see inside a gap narrower than the scan or at the point of a `!=`.

**Step 1. The reference** (leaves ε₂, ε₃, ζ). For a part with a finite list of candidates for each unknown, it tries every combination through a trial, keeps those that fit, compares them by specification 2.2 (the closeness of each `==` from the measures, then the written objectives rank by rank from the terms' values under each trial, then the default), and answers by 2.3. Nesting needs no code of its own: under a trial the engine works the inner instances out, and their own solves run. It replaces the instance layer's test solver, which is deleted; the runner then loads every entry that lists candidates with the reference. It is exact wherever a part's lists hold every candidate. For a real-valued unknown it answers the listed problem, which is another problem (specification Part 4); the catalogue says of each entry whether its lists prove its answer.

For the default of one real unknown that no used objective reads directly, no rule over listed values alone gives the midpoint of the widest stretch that fits. So the reference has a stretch finder of its own, through trials only (leaf ζ): it tries each listed value; between a listed value that fits and a neighbour that does not, it halves on the fit verdict down to the stated tolerance; then it takes the midpoint of the widest stretch so found, and tries it once. An entry's list for such an unknown must bracket every stretch, with a value that does not fit beyond each end, and the catalogue says of each entry whether its list does; a run of fitting values that reaches the first or the last listed value answers "none found". Existing corpus entries were written for the test solver, and some list too few values for that, or pin a listed value that is not the midpoint (`solve-braces/instance-made-in-braces-belongs-to-writer`: `shaft_d >= 4mm` and `shaft_d <= 4mm`, listed 5 mm and 4 mm; `purposes/purpose-inside-owner-still-only-checks`: 1 mm to 2 mm, listed 3 mm and 1 mm, midpoint 1.5 mm not listed). The catalogue's "Last part C. Existing entries the default touches" lists each such entry with its widened list and, where it changes, its re-pinned answer; leaf α₂ writes them. A leaf that meets another existing entry whose list does not bracket a stretch widens the list, never an answer, records it in the entry's `note`, and disputes the answer if it then differs (section 6). A default row of the reference is compared within the stated tolerance. **This widens "only tries listed candidates"**, the words of the option Leo picked on 2026-12-12 ("By building the reference"): the reference also tries values between two adjacent listed ones, and the midpoint. He was told so on 2026-12-15 and did not object; gate θ₁ brings it to him (specification Part 5, point 19; decision D15). The other choice is a reference with no default, under which gate θ₁ shows nothing run about the default.

**Step 2. Searches driven through trials** (leaves κ₁, κ₂, λ, μ, μ₂, ξ). Every step of these searches is a trial.

- *A part's plain formulas as one problem* (κ₁). The existing solvers' pieces for bounds and refutation take one flat problem: unknowns, constraints and dependent cells as expressions over one numbering of cells, and a table of values (`solver/derive.rs::ProblemParts`, which borrows only types of `reify-ir`). On the new engine a constraint is a unit of source whose references are numbered within that unit, each naming a root (the instance, the writer, an element) and steps; which place a reference names is settled by the instance crate's rules for arguments, defaults, braces and collections. So the flat problem is built in the instance crate, as a second public module beside the walk: for a part, it reads the units of the constraints that count and of the cells between them and the unknowns, resolves each reference to its place, renumbers them into one numbering (`CompiledExpr::map_value_refs`), and takes the values read before the first trial. It marks a constraint that reaches the unknowns through anything but plain formulas (an inner solve, a count, a made instance, a member whose kind is not an expression) as not plain, and leaves it out. The module returns types of `reify-ir` only, so the instance crate still does not depend on `reify-constraints`. Leaf κ₁ also makes public in `reify-constraints`, without changing them, the pieces that take such a problem: `solver/derive.rs::derive_domains` and `ProblemParts`, the interval contraction of `hc4.rs`, the residual functions of `solver/residual.rs`, and the types they exchange.
- *Discrete* (κ₂): the reference, with the candidates derived from the problem: both values of a boolean; every variant of an enumeration's type; an integer's range, from the bounds the flat problem gives. An unknown of any type that an `==` pins to a value its part cannot affect has that value as its one candidate. The size of a domain and the number of combinations tried are settings. Within its settings it is exact. An unknown for which no candidates can be derived (an integer bounded on one side; a text or a structure that nothing pins) answers "none found", and says that no search has candidates for it.
- *Real* (λ, μ, μ₂): a simplex search written as a loop that the solve body drives: the search asks for points, the body evaluates each by a trial, and the search is told the measures and the terms' values. It is new code in `reify-constraints`. Its cost comes from those. Its ranges and starting points come from the flat problem where the part's bounds are plain, and from the range setting otherwise. It answers "no value fits" only where interval arithmetic on the flat problem shows it; otherwise it answers "none found" and names what stopped it. A proposal that an inequality turns down is moved to the nearest point that fits before it is proposed: the existing solver's penalty method lands outside a bound it presses against, by half a micrometre for a length with unit slope, and falls back to its starting point, which is where the 14 mm comes from. λ finds a fitting candidate and the best rank by rank, each rank among the candidates with exactly the earlier ranks' values, as a tested claim: one search and one verdict per rank that has more than one candidate left (5.7). It meets an `==` as closely as possible first, and it builds the two cases Leo ruled on 2026-12-13: a value just inside a strict bound, with its note; and "none found", naming the range setting and the missing bound, where the objective runs to the edge of the range. A `Money` objective is an objective like any other: no margin is added (Leo, 2026-12-15, "Remove both").
  - **μ** adds the default for one real unknown that no used objective reads directly, the others held (5.7), and the verdict, unknown by unknown, on whether the `==` comparison and the objectives leave one value (a second search from other derived points; per rank where ranks exist). Its search has no start value. (1) A window: the unknown's range contracted by the part's plain constraints of the flat problem (`hc4.rs`); a side no plain constraint bounds is the edge of the range setting. (2) One trial at each such edge: where it fits, a stretch reaches the edge, and the answer is "none found", naming the missing bound. (3) Where interval arithmetic on the flat problem shows that the whole window fits, five trials: just inside and just outside each end, and the midpoint, which is the one that accepts. (4) Otherwise a scan: `default_scan_steps` + 1 trials at equal steps between two constraint sides, or `default_scan_steps_per_decade` per factor of ten where a side is the range setting, and one trial just outside each constraint side. (5) Between two adjacent scan points, each change of sign of a comparison's measure, and each change of the verdict with no such change, is located by halving to the stated tolerance; at most `default_stretch_ends` changes per scan. (6) One trial in each cell between located changes that holds no scan point, and one at each change with fitting values on both sides (a `!=`). (7) The stretches are runs of fitting cells, and the value, "not unique" with two values shown, or "none found" follows from 5.7; the value is tried once and accepted by the acceptance module. A decided value the default gives carries its stretch. Trials, as estimates worked by hand and not measured: T = E + (N + 1) + O + Σ ⌈log₂(gap / τ)⌉ + C + X + A, with E the sides at the range setting (0 to 2), N the scan steps, O the constraint sides (0 to 2), one halving count per located change, C the cells with no scan point, X the changes with fitting values on both sides and A one or two; or 5 where (3) applies. With N = 32: `t >= 3mm`, `t <= 12mm`, 5 trials; the `Slot` (a gap from 5 mm to 9 mm in 3 mm to 12 mm), 54; `t != 5mm` in 3 mm to 12 mm, 46; `2 * t >= 10mm` alone, 1. Nested, each outer trial runs the inner solve: the model with a beam inside (55 mm), 35 outer trials and 175 inner, 210 in all, against 1,225 without the five-trial path inside; `AsmH10` (60 mm and 30 mm), 56 outer and 280 inner, 336. What is claimed and not proved: that between two adjacent scan points no comparison changes sign twice; a stretch narrower than the spacing that no change of sign reveals is missed, the value given still fits (C1), and the decision's stretch shows what was found. λ's fitting candidate is added to the scan points, so a fitting set the scan cannot see is not missed where λ found it. Only path (3) is proved, up to the solver's arithmetic; whether it is available is section 16's.
  - **μ₂** adds the default for several tied real unknowns: rooms (5.7). A room is found by a line search through trials along one unknown, the others held; the candidate whose smallest room is largest is sought, then the next, from starting points derived from the problem, and rooms of different dimensions are never compared. Its cost is about 2n line searches per candidate, each of 5 to 24 trials, inside a search over candidates of several hundred steps (an estimate, not measured).
  - Leaf ν, which was to add the cost forms of the language specification's 10.8, was cancelled on 2026-12-15 by Leo's ruling "Remove both".
- *Both in one part* (ξ): each combination of the discrete unknowns, with a real search for the rest. Combinations are compared by the `==` comparison and the objectives only: the default never ranks two candidates that differ in a discrete unknown.

A real search states the tolerance of its decided values (specification Part 3): two values within it are the same value. An entry run with a search compares a real value within that tolerance; an entry run with the reference compares exactly, as today, except a value the reference's stretch finder gave (step 1), which is compared within the stated tolerance. What shows the tolerance can be reached: for one unknown, a search that brackets the answer goes from the 10 m range to a micrometre in 24 halvings, against a step setting of 1,000; for several unknowns it is tested and not shown, the old engine's own tests assert one part in a million on the same models, and the sweep is the test here. A problem on which the search cannot reach it answers "none found", naming the step setting.

**Step 3. The real search's own arithmetic, as a step of speed** (leaf ο). For a part the flat problem covers whole, the same search evaluates a point by the solver's own arithmetic on the flat problem (`solver/residual.rs`), in a section (`Cx::exclusive`) on a resource the host registers for solver arithmetic, and proposes; one trial accepts. The search, its starting points and its settings are those of step 2, and both evaluate formulas with the same expression evaluator, so the proposals are expected to be the same bits; the signal is that the sweep's table does not change and that trials per solve fall. Measured on 2026-12-08, before #10570 landed: one trial costs 35 to 61 times one evaluation by the numeric solver's own cost function. One resource puts the arithmetic of every plain solve of a session on one thread; that is recorded for task #10551.

**Step 4. One step of power** (leaf τ). The model with a beam that has a `k` at only one `len` (entry `nested-only-fitting-point`: 48 mm and 2 mm): the reference, handed 48 mm, decides it; a search through trials answers "none found" and names the inner constraint that ties the two, which is the "reported at first" Leo ruled. τ lets the outer search use the inner part's flat problem to find a starting point. That is a way of searching and not a second meaning: the answer is still a candidate that a nested trial accepted.

### 5.7 Objectives: what is built

Replaced on 2026-12-15. Until then this section built three cases of objectives and refused the rest, by Leo's ruling of 2026-12-09 ("Its own design, soon"); the design he asked for ruled every one of them, and none of the interim rules is built. The table says what this plan builds and which leaf builds it. The specification's sections state each rule, and its Part 6 has his words; the labels below are those of his picks.

| What | Built by | Specification | Ruling |
|---|---|---|---|
| **Who decides.** An `auto` written as an argument, by name or by path through subs to any depth (`sub m : Mid { leaf.t = auto }`), is its writer's unknown; the receiving instance decides nothing for that parameter; nothing is inherited and nothing is taken by reading. Where two definitions write one parameter, the outermost holds. A path through a guarded sub is checked when evaluated. A path in a call's arguments is not accepted yet | ψ₂ (grammar, syntax tree), ψ₃ (a plain value by path), ψ₄ (`auto` by path) | 1, "Unknown"; 2.8 | "Claim by path", 2026-12-13; "The outermost line holds", "Checked when evaluated" and "Later, with a task", 2026-12-15 |
| **Used objectives.** A part's solve uses every term of every objective inside the owner that an unknown of the part can affect, by any route, the answer of a solve below included; an unknown passed as an expression is followed | γ₁ (the relations), ε₁ (a cell per term), ζ (the reference), λ (the searches) | 2.2, "Used" | "Like a constraint", 2026-12-13; the sixth smaller point, 2026-12-15 |
| **Ranks.** An objective's writer is the instance whose definition's text holds the line, a braces line counting as its writer's; the user's before the used part's; the result records each part's ranks, and what settled each decided value | ζ; η carries the record to the cell and the report | 2.2, "Writer", "Before", "Rank"; 2.3, "Decided" | "User before used", 2026-12-13; the third smaller point, 2026-12-15. The count of a rank is PROPOSED (gate θ₁) |
| **Within a rank.** Terms of one sense and one dimension are added; a constant factor is distributed over a sum; a term that is not a sum ties every unknown that can affect it | γ₁ (terms), ζ | 2.2, "Within a rank"; 2.6 | ruled as shown, 2026-12-13; the first and fifth smaller points, 2026-12-15 |
| **Between ranks.** A later rank chooses only among candidates with exactly the earlier ranks' values; the tolerance a solve states is of its unknowns, never of an objective's value | ζ (exact, over lists); λ (a tested claim) | 2.2, "Between ranks" | "Exact", 2026-12-15 |
| **A rank that cannot compare.** A `minimize` beside a `maximize`, or two dimensions, in one rank leave the candidates best for every objective in it at once, and conflict only where there is none (reading "objective" there as a rank's sum is PROPOSED: specification Part 5, point 22); an objective that cannot be evaluated is treated alike. The unknowns still open have no value, with the reason "objectives conflict" or "objective undetermined"; an unknown an earlier rank settled keeps its value | ζ; η (the reasons reach the cell and the summary) | 2.2, "A rank that cannot compare"; 2.3 | "Only a real conflict", 2026-12-15, which narrows the second smaller point of the same day |
| **The default for one real unknown.** Only where no used objective reads the unknown directly; the midpoint of the widest unbroken stretch of values that fit; an `==` met first; a `!=` ends a stretch; two widest stretches are not unique; a stretch that reaches the edge of the range setting is "none found"; never ranking candidates that differ in a discrete unknown | ζ (the reference's stretch finder, 5.6); μ (the search); ξ (mixed parts) | 2.2, "Third"; 2.3 | "Only what no objective reads", "By what fits" and "All four stand", 2026-12-14 |
| **The default for several tied real unknowns.** Rooms: the largest smallest room, then the next; rooms of different dimensions never compared. Until its search is built such a part answers the failure "not built yet", naming μ₂ (5.4) | μ₂; ζ and μ answer "not built yet" until it lands | 2.2, "Third"; 2.7 | "Rooms, confirmed when built", 2026-12-14 |
| **The reports.** An objective that can choose nothing is a compile error naming the lines to write; one that reads an unknown decided below beside unknowns it can choose is a warning naming the line; one that reads no unknown anywhere is a compile error. A constraint that reads an unknown decided below only checks, and its report names the claim line when it is violated or undetermined | ψ₅ (on the second output; the hint with η's reports) | 2.8, "The reports" and the bullet after it | the compile errors and the warning: the fourth smaller point, 2026-12-15; a constraint outside only checks: 2026-11-25. The hint on a violated constraint is no ruling: told to Leo on 2026-12-15, not asked (decision D20), and PROPOSED |
| **The refused forms.** `auto(free)` for a value and `cost_robustness_tradeoff` are compile errors of the second output; a `Money` objective is an objective like any other, with no margin. The type-argument and placement forms of `auto(free)` stay as they are | ψ₁; λ for a cost objective | 2.3, "`auto(free)` is not accepted for a value" | "Change to: remove it", 2026-12-14 and 2026-12-15; "Remove both" and "Keep both as they are", 2026-12-15 |

**As built (ψ₁, #12084).** The second output refuses `auto(free)` written for a value with `FreeAutoOnValue` (`crates/reify-eval-source/src/free_auto_value.rs`), and a `minimize` or `maximize` whose expression is a call of `cost_robustness_tradeoff` with `CostRobustnessTradeoffNotAccepted` (`src/tradeoff_objective.rs`). Both are read from the syntax tree beside `auto_placement::rejections`, over every member `src/written_members.rs` reaches (child scopes included), and the first also over every function's parameter defaults and body. A placement is told apart by its slot, a sub's `pose_expr` that is itself the `auto`, so an `auto(free)` inside a placement's expression is still refused; a type argument is a `TypeExprKind`, never an expression; neither form is refused. An `auto(free)` another rule refuses also gets this code, except inside a purpose's body, which neither rule walks: the purpose rules alone judge it there (`AutoInPurpose`, and `ObjectiveInPurpose` for a tradeoff objective). The sweep's `rulings.rs` maps both codes to these rulings. Scenario S1 (`scenario_s1_refusals_leave_old_compile`, in the `sources_that_stop_compiling` target) compiles every tracked `.ri` outside the corpus with the strict old compile and finds neither code. The word `refused-forms` is built.

**What the rulings left open, and where each goes.** Each is built as the specification states it, a catalogue entry pins the lean and says what the other reading gives, and the gate or task named brings it to Leo.

- Gate θ₁ (#11844): a level that writes no used objective adds no rank (Part 5, point 15); where the objectives leave only part of a stretch, the candidate with most room in what fits (point 17); an objective that cannot be evaluated under some candidates only (point 4); the reference's stretch finder (point 19, decision D15); the exact conditions of the compile error and the warning, and "reads directly" through a guard or a count (point 21); "best for every objective" within a rank read as best for every sum (point 22); a part made by an argument written in braces (point 23); the other PROPOSED sentences of specification 2.2 and 2.8.
- Gate θ₂ (#11858): a stretch that ends at the edge of the range setting beside a bounded one, and a stretch a limit ends (point 14); a rank whose objective presses on a strict bound, followed by a later rank or the default (point 18); the rooms models, with `Pair` and the `w == 2 * t` plate, with run answers (point 20); and, as ruled on 2026-12-14, whether the compile error for a plain `auto` bounded on one side stays on the new engine.
- The decision task for the two claims the path form does not reach (filed outside the leaves, section 11), which waits on leaf ψ₄: a claim in a call's arguments (`Mid(leaf.t: auto)`), and a claim through a collection, one unknown per element or one value shared by all (specification Part 5, point 16). Until Leo decides, a collection hop is the compile error "not accepted yet" (decision D18).

**The tracked sources.** None changes before the switch: the instance plan's rule that no tracked file changes meaning or stops compiling before the switch stands (decision D14). Leaf ψ₆ commits the dated list of each tracked `.ri` source and each Rust test the rulings change, with what each needs (drop the word `free`; an objective; a bound; a claim line; deletion with its tests; a number that changes) and who reads it, for task #10551; and, for each source whose change is more than deletion, a corpus entry holding it as it will read after the switch, with its answers by the rulings. Leaf ρ's sweep puts each source the second output refuses for one of these rulings in a class of its own, "changes at the switch, by a ruling".

**As built (ψ₆, #12088).** The list is `docs/notes/sources-the-objectives-rulings-change.md`, dated at main `76e793ee5d` (2026-12-16) and not maintained afterwards. It has one row per tracked `.ri` source outside the corpus that the rulings change, with its classes, what it needs, who reads it, the second output's code and its corpus entry; the forms left unchanged ("Keep both as they are"); the open rows; the class (f) numbers; the counts against 5.12, which agree (49 written `auto(free)`: 45 for a value in 24 files, 3 type arguments, 1 placement); and a section "Rust tests" with one row per test function. Two rules were applied the same way everywhere. A source is deleted with the tests that read it only when every reader asserts a removed thing, or when it holds nothing but a removed form; otherwise it takes the smallest edit that keeps it compiling with an answer. Claim lines are written in braces at depth one (`sub plate : Plate { quantity_produced = auto }`), never in the call form. The theme `solve-sources` is added to `corpus_tree.rs::THEMES`. Its 17 entries are each named for its source's file stem in kebab case, hold the source as it will read after the switch, and need `tracked-sources` beside the words their answers need:
- `objective-no-conflict` (`crates/reify-cli/tests/fixtures/objective_no_conflict.ri`);
- `discrete-choice` (`examples/best_practices/discrete_choice.ri`, a bound added);
- `fea-bracket-minimize-mass`, `integration-corner-cases` (`AutoFreeMulti`), `integration-full-v01` (`Assembly`), `multi-aspect-objective`, `whole-model-cost-min` and `whole-model-joint-drive` (the claim lines), each from `examples/<stem>.ri`;
- `auto-reach-conn-constrained-free-type`, `auto-reach-conn-free-connect-param`, `dic-min-unconstrained`, `dic-min-unread`, `discrete-balance-inline` (an objective added), `discrete-balance-lets` (an objective added), `discrete-balance-min`, `ssc-single-root-free` and `ssc-two-roots-free` (a bound added), each from `tests/prd-gate/fixtures/<stem>.ri`.

Existing entries carry two sources: `examples/continuous_cost_min.ri` (`solve-searches/cost-objective-on-a-strict-bound-decided-just-inside`) and `tests/prd-gate/fixtures/discrete_mixed_money.ri` (`solve-searches/discrete-and-real-unknowns-in-one-part-money`). No class (f) tracked source was found, so none has an entry. `solve-sources/integration-full-v01` was disputed (`corpus/disputed.toml`, esc-12088-1) until #12242: scenario C1 found that `Assembly`'s copy under another name differed in its units on the second output, which its `meta` block caused, and no objectives ruling did. That was a defect of the second output, a meta read's unit content naming the definition; #12242 fixed it and removed the row. One row is open, `examples/interpolation.ri` (esc-12088-2): dropping `free` leaves an unknown with no bound, which answers "none found" and changes its pinned text, and `= undef` is not one of the kinds.

The generator of `docs/notes/instances-sources-that-stop-compiling.md` gains a list for files both compiles refuse (`sweep.rs`, `refused_by_both`; `PartOneRow` renamed `RulingRow`; `report.rs`, the section "Beside part 1"). Each such file keeps its census category, and only its refusals a ruling names are listed. That list holds `tests/prd-gate/fixtures/dic_min_unread.ri`, which the old compile refuses with `E_OBJECTIVE_INERT`. Its workspace run lists `FreeAutoOnValue` on exactly the 24 class (a) value files (45 refusals) and `CostRobustnessTradeoffNotAccepted` on exactly the 2 class (b) files (4 refusals). The word `tracked-sources` is built.

### 5.8 The reasons a solve may give, and the reports

The list is closed and is fixed here. Leaf β builds it as one type in the instance crate's seam, because the unknown's cell, the summary and the host's answers name it; leaf ε₂ gives the reasons; leaf η carries each to the unknown, the summary and the report. A leaf that needs another reason adds it to this section and to the type in the same change. Amended on 2026-12-15: the two reasons a written objective gives, what settled a decided value, and the record of a part's ranks are added, and leaf ζ adds them to the type in the instance crate's seam, whatever leaf β built; the notes for a container's objective and for a margin, and the warning that `auto(free)` took one, are gone with the rules that gave them. No decision carries a warning.

| An unknown's decision | Carries | Class |
|---|---|---|
| decided | the value; what settled it (`settled_by`): `pinned`, where the `==` comparison left one value; `objective`, with its rank; or `default`, with its stretch (the two ends of the unbroken stretch whose midpoint it took); a note where the value sits just inside a strict bound, the only note | |
| no value fits | each constraint that turned a candidate down, with its verdict at the trial of the best point; where the cause is an inner solve that decided nothing, that solve and its reason | other |
| not unique | two best candidates that differ in this unknown | other |
| none found | what stopped the search: a setting and its value; or the edge of the range setting, with the bound that is missing; or that no search has candidates for an unknown of this type. The best point, and the verdicts at its trial | other |
| objectives conflict | the rank, and the objectives of it that no candidate left is best for at once, each with its writer and its line | other |
| objective undetermined | the rank, the term that cannot be evaluated, and its cause | other |
| presence undetermined | the guard and its cause | the cause's own |

**A part's ranks.** The solve's result records, for each part, its ranks in order: each rank's terms, each with its `writer`, the line's text, its `sense`, and `in_braces_of` where it is written in a sub's braces; and what the rank did: `narrowed`, `flat`, `not-reached`, `conflict` or `undetermined` (Leo, 2026-12-15, the third smaller point: the result records which objectives it used, in order; the form is this plan's). This replaces the case of the old 5.7 that a decision named (`own-objective`, `parameter-objective`, `default`, `pinned`).

**The hint.** The report of a constraint that is violated or undetermined names each unknown it reads directly that is decided below, with the line that would claim it (decision D20; leaf ψ₅, with leaf η's reports). A constraint that holds says nothing more.

The class is the instance layer's (`cause.rs::Class`): "partial" marks what is undetermined only because a root's parameter has no value or an argument is an explicit `undef`, which the flag for a deliberately partial design allows; "other" fails `check` with or without the flag. A constraint that is left out is undetermined with its own cause's class, as today.

| A solve's failure | When |
|---|---|
| cycle | the solve is on a ring (contract 7.7) |
| blocked | something it must read before its first trial failed; or a constraint that counts, or its guard, answers a failure for a cause no unknown of the part can affect (decision D10) |
| not built yet | a kind of problem this plan has not built: with the kind and the owning task's number, or the leaf that builds it (several tied unknowns: leaf μ₂) |

Today `Decision::cell_result` drops the solve's reason and every undecided unknown reads the one fixed cause `Cause::SolveFoundNothing`. Leaf η makes the reason reach the unknown's cell, and makes an unknown that a solve tried and did not decide show in the summary in its own right, whether or not anything reads it.

**The report for a loop.** The core's failure "cycle" names no place (`failure.rs::Failure::Cycle` is a unit variant), and a node on a ring is answered by the core and not by its own body. So the report is built by the report node, which is off the ring: nothing on the ring waits on it. Where its solve answers "cycle", it reads again each cell the solve is given and takes those that answer "cycle": a cell through which the loop closes answers "cycle", and one that only reads another ring answers "blocked". It then reads the `problem` of the instance that wrote those arguments, which says which unknowns of which instances each of them reads (5.3). It answers: its own solve; the reads that close the loop on its side; the solves those reads lead to, its neighbours on the ring; and how to decide them in one place: the `auto`s to write at the use site, in the instance that wrote the arguments. On a ring of three or more solves each report names its neighbours, and the reports together name the ring. How a surface words it is the session layer's.

Which of several independent faults is named first is not specified (Leo, 2026-12-08).

### 5.9 Cancelling and progress

Both go through what the core gives a running body (Leo, 2026-12-12). A search driven through trials checks `Cx::cancelled` between steps; a cancelled body is dropped and nothing is stored (contract 2.5). That is leaf π₁, and it needs nothing the core lacks. Progress is leaf π₂: the search's own arithmetic runs in a section and reports through `Section::progress`; a search through trials reports through `Cx::progress`, which is not built (core task #10574, which waits on the blocked #10572).

The progress callback that task #10547 added to `DimensionalSolver` has no caller on the new engine, because that solver's loop is not hosted. Carried requirement A of task #10610 is met by the stepped search reporting for itself; the callback goes with the old path at the switch, which is recorded for task #10551, with the second hop from the core out to the GUI's overlay.

### 5.10 Settings

Each count that ends a search, and each hidden range that changes an answer, is a setting with today's value as its default (Leo, 2026-12-12). A setting is a snapshot input that the solve body reads before its first trial, so it is in the key (contract 7.6, "A body's own work"), and an entry of the corpus sets one in its `[settings]` table. Leaf ι builds one table of them, in one file, and no search holds a limit as a constant. Running out is the decision "none found", naming the setting.

| Setting | Today's value (the default) | From |
|---|---|---|
| steps of a real search | 500 for each unknown plus one, and at most 5,000 | `solver/core.rs::FEASIBLE_OPT_ITERS_PER_DIM`, `MAX_ITERS` |
| combinations tried by a discrete search | 100,000 | `cpsat.rs::ENUMERATION_NODE_BUDGET` |
| values in an integer's domain | 1,000 | `cpsat.rs::MAX_INT_DOMAIN` |
| discrete combinations in a part that also holds real unknowns | 64 | `mixed_solve.rs::MIXED_ENUMERATION_NODE_BUDGET` |
| the range of a real unknown on a side no constraint bounds | 1 micrometre to 10 m for a length; minus one turn to plus one turn for an angle; minus to plus one million in SI otherwise | `domain.rs::default_bounds_for` |
| scan steps of the default's search between two ends that constraints give (`default_scan_steps`) | 32 (new; no value of today's) | leaf μ. What the search can miss is a stretch or gap narrower than one step that no single change of a comparison's sign reveals, so it changes an answer |
| scan steps per factor of ten, where a side is the edge of the range setting (`default_scan_steps_per_decade`) | 8 (new) | leaf μ, the same on such a window |
| changes the default's search locates in one scan (`default_stretch_ends`) | 64 (new) | leaf μ: a count that ends a search |

A row for the cost margin (2 percent, at least 1e-9 in SI, from `solver/floor.rs`) stood here until 2026-12-15; Leo ruled the margin removed ("Remove both"), so it is no setting. The three new defaults are chosen, not measured (section 16). Halving needs no count: it ends at the stated tolerance, in at most 24 steps for a length.

The range is where a search looks, and never an answer: an objective that runs to its edge, on a side no constraint bounds, answers "none found" (Leo, 2026-12-13), and so does a stretch of the default that ends only at the edge (Leo, 2026-12-14, "All four stand", point 4). What is arithmetic and not a setting (the tolerance at which a search calls itself converged) is covered by the kind's version. What is language meaning (the tolerance of `==`, `reify_core::scalar_tolerance`) is neither. Where a setting is written by a user is the session layer's.

### 5.11 The corpus

The catalogue lands with this PRD and is frozen when leaf α turns it into files, as the instance plan's was. Leaf α also:

- adds the words of this PRD to the runner's vocabulary of needs, each owned by one leaf (section 12.2 names each leaf's word), and retires `solve-real`, whose owner, task #10610, closes when this PRD is decomposed. The eleven entries that carry it are re-tagged with the words they need;
- gives the eight existing entries with open rows the answers the rulings give (the catalogue's last part lists each row; a row no ruling answers stays open and is listed for Leo at gate θ₁);
- adds the forms an expectation needs: an unknown's decision and what it carries (5.8); a failure by code with the task it names; which constraints count for an unknown and what ties unknowns, read from `problem`; which unknowns can affect a place where a gap starts; a verdict's measure; an instance's groups; a setting; a real value within the tolerance a search states; one of a set of values;
- lets an entry pin one answer for the reference and another for the searches only where the catalogue says so, and only as "none found" against one of the three answers (specification Part 3).

An entry that lists candidates is run with the reference. An entry is also run with the searches when it needs a search's word, with its candidates ignored. From leaf κ₂ on, the runner compares the two on every entry whose unknowns are all discrete and whose lists the catalogue marks as holding every candidate, in both orders of request. The one entry that pins "none found" for the searches and a value for the reference says so from the start, with the word of the leaf that removes the difference (`nested-point`, leaf τ), so no leaf edits an expected answer. Property tests over generated small models do the same in every order of candidates, as the model checks of 2026-12-01 did. The two-places run and the edited-session run of the instance plan apply to every entry unchanged.

**As built (α, #11834).** The keys are the ones `tests/corpus_runner/entry.rs`, `expectation.rs`, `decision_form.rs`, `relation_forms.rs` and `solve_settings.rs` accept. An unknown word, form, decision word, note kind, warning or setting fails the load, naming it. Section 15, point 1, is decided as follows. A decision is the row form `decision = { word, ... }`. `word` is `decided`, `no-value-fits`, `not-unique`, `none-found` or `presence-undetermined`, or a list of them where any one may answer (`["decided", "none-found"]`). A decided value is at most one of `value`, `one_of = [...]`, `range = { above | at_least, below | at_most }` and `near = { value, within }`, and only beside `decided`. What a decision carries is a key allowed only beside the word that carries it:
- with `decided`: `terms` (`own-objective`, `parameter-objective`, `default` or `pinned`: the case of specification 2.2 that gave them), `notes = [{ kind, objective?, task? }]` with the kinds `strict-bound`, `container-objective-not-applied` and `robustness-floor-applied`, and `warnings = ["free-took-one"]` (leaf α₂ retired `terms`, for which `settled_by` stands, both later note kinds with a note's `objective` and `task`, and `warnings`: "As built (α₂, #12081)" below);
- with `no-value-fits`: `named` (the constraints the reason names) and `inner = { path, word }` (an inner solve and its reason);
- with `not-unique`: `shown` (the two candidates shown) or `shown_from` (a set two of which are shown);
- with `none-found`: `stopped_by` (`{ setting, value }`, `{ range_edge = "lower" | "upper", missing_bound = "below" | "above" }` or `"no-candidates"`) and `tie` (what ties the unknown);
- with `presence-undetermined`: `cause`.

A failure is still the bare code (`failure = "cycle"`), or a table `{ code, task?, kind?, objectives?, blocked_by? }`. The code `not-built-yet` is added; `task`, `kind` and `objectives` are carried by it alone, and `blocked_by` by `blocked` alone. The other forms, one per row as before:
- `counts = { constraints, not }` and `ties = { unknowns, by }` on an unknown;
- `gap = { starts_at }` on a constraint, and `affected_by = [...]`;
- `groups = [[...], ...]` at a planning node;
- `measure = { differences = [...] }` or `"none"`;
- `counts_failure`;
- `report = { solves, closing_reads, auto_at }`, the report for a loop, each closing read as its source text;
- `check = "fails" | "passes" | "passes-with-partial-flag"`;
- `differs_from = { path, by_more_than }` and `near_path = { path, within }`, how two answers stand (retired by α₂ with `cost-forms`);
- `not_failed = {}`;
- `duty = { away_from_edge = "agree-within-declared-tolerance" }` or `{ at_edge = [words] }`, what a solve over a result that is not deterministic owes.

Each row may also carry:
- `run = "searches"`;
- `nested_point = "built" | "unbuilt"`, and `"unbuilt"` only on a `none-found` decision;
- `settings`, the settings the row is asked under;
- `tolerance = { of, times }`, a real value compared within `times` the tolerance the search states for the unknown at `of`, which requires `real-search`;
- `as_written`, the catalogue's cell verbatim where the form says less.

An entry may also carry `options_not_picked`, and `candidates_line = { holds, text, roots_yes? }`, where `holds` is `yes`, `partly`, `no-real-valued` or `no-other-reason` and `roots_yes` goes only with `partly`. `[settings]` holds `path_depth` beside the keys of 5.10: `real_search_steps`, `discrete_combinations`, `integer_domain_values` and `mixed_discrete_combinations` (counts), `real_range = { length | angle | other = { low, high } }` and `cost_margin = { fraction, floor }` (retired by α₂, which added the default's three settings). One closed list of those keys is read by `[settings]`, by a row's `settings` and by `stopped_by`, so leaf ι's table names each setting by these keys. The answer notation gains a rational magnitude (`200/3 mm`, which the catalogue states exactly) and a text value, quoted inside the notation (`value = '"acme"'`).

Each new form requires the words an entry must need for the row to wait for the leaf that compares it (12.1 rule 9), in one table (`Form::required_words`). The loader refuses a row whose words the entry does not list. The words each form requires:
- every decision: a word built at or after the reference (below), since ε₂ compares a decision;
- a decision that carries any key: `solve-report`, compared by η;
- a `stopped_by` naming a setting or the range edge, a row's `settings`, and an entry's solve settings: `settings`;
- `counts` and `ties`: `counts`;
- `gap` and `affected_by`: `gap-origins`;
- `groups`: `groups`;
- `measure`: `measure`;
- `duty`: `result-in-solve`;
- `report`: `solve-report`, to which the catalogue's Needs rule gives the report for a loop;
- `check` and `counts_failure`: `solve-report`, compared by η;
- a failure naming what blocks (`blocked_by`): `solve-report`, compared by η;
- a failure naming a kind or a task (`kind`, `task`): `groups`, compared by δ;
- a failure naming objectives (`objectives`), and `not_failed`: `objective`, compared by ζ;
- `differs_from` and `near_path`: `cost-forms`, compared by ν (all three retired by α₂ with ν).

A failure requires one word for each part it pins, so a failure naming objectives and a task requires both `objective` and `groups`.

A word built at or after the reference is `reference` itself or a word whose leaf follows ε₂ in 12.3: `objective`, `solve-report`, `settings`, the six search words and `result-in-solve`. The vocabulary's one table marks each `at_or_after_reference`. γ₁, γ₂, ε₁ and δ precede ε₂, so `counts`, `gap-origins`, `measure` and `groups` are built before `reference`. An entry needing only those and the instance plan's words would be ready before ε₂, and would fail naming it. A decision that carries a key already requires `solve-report`, one of these words. When α added the rule, the corpus held no entry pinning a decision without such a word.

One form requires no word: a bare `not-built-yet`, answered by β, which owns no word.

Which forms are compared yet is a separate match in `answer_check::mismatch`, with one arm per form of this plan. Until its leaf writes the comparison, each arm answers with a mismatch naming that leaf (`not_compared_yet`), never a skip. A leaf that writes a form's comparison replaces that form's arm with it, in the change that builds the answer. It leaves `Form::required_words` as it is: the words an entry needs for the form do not change once the form is compared.

The two runs are two files of `tests/corpus_runner/`. `row_placement.rs` reads an entry's needs and rows alone: which runs the entry has, which rows each compares, and how. `runs.rs` holds when each run is ready over `built.toml`, and replaces the one readiness rule. The loader's check that a row is compared in some run reads only `row_placement.rs`, so no module cycle runs through the entry's load rules.
- **Which runs.** An entry that lists candidates has a run with the reference. An entry that needs a search's word has a run with the searches, its candidates ignored. The search words are `discrete-search`, `real-search`, `default-search`, `rooms-search`, `mixed-search` and `nested-point`, marked in the vocabulary's one table (α₂ added `rooms-search` and retired `cost-forms`). An entry with neither has a single run.
- **When each is ready.** The reference waits for every word but a search's, the searches for every word but the words that gate rows (`nested-point`, and from α₂ `rooms-search`), and the single run for every word. A disputed entry has no run.
- **Which rows each compares.** The reference compares a row only when the row's root lists candidates and the row is marked neither for the searches nor `"unbuilt"`. The run with the searches compares a `"built"` row only once its gating word (`nested-point`, or from α₂ `rooms-search`) is built, and an `"unbuilt"` row only until then. The single run compares every row not marked for the searches. A row compared in no run fails the load.
- **Entry-level rows.** The compile and roots rows belong to the entry and are checked once when any run is ready: in the reference where the entry has one, else in its one run. The run with the searches waits for every word the reference waits for, so it is never ready alone on an entry that has a reference.
- **Values with the searches.** A value in the run with the searches is compared exactly, as in the reference, unless the entry needs a search that states a tolerance (every search word but `discrete-search`, marked `tolerance` in the vocabulary's one table) and the row pins a number: a number, a list or structure holding one, a decided `value` or `one_of` holding one, or any `range` or `near` (`row_placement::comparison`). Such a row is compared within the tolerance by λ, which compares an integer answer exactly, and is a mismatch naming λ until λ writes the comparison.
- **Waiting counts.** `waiting.toml` keeps its formula, an entry counted under every owner of an unbuilt word. Where the reference is ready, the unbuilt words are the search words, so this is the rule's count.
- **Whole-corpus scenarios.** Scenarios C1, C2, C3 and C6 compile every entry, ready or not, and leave out a disputed entry and, from α₂, an entry whose sources no check parses yet because it needs an unbuilt `path-argument` (`scenario_corpus::scenario_entries`, which reads `parse_check::ParseExpectation`; section 15, point 10).

The vocabulary's owner column has three kinds, a leaf of the instance plan, a leaf of this plan and a task, plus a search mark. `owned_by_instance_plan` (until now `owned_by_this_prd`) keeps the compile-error code rule to the instance plan's words. The words of 12.2 are added with their leaves, with `result-in-solve` for υ (#11859) and `opening-decided-values` for task #11465 (named after the instance layer's `Unbuilt::OpeningDecidedValues`). `solve-real` is retired: a file that lists it fails to load, naming it. The eleven entries of the catalogue's Last part B carry the words its table gives. `values/value-carries-type-parameters-and-decided-values` also carries `opening-decided-values`. The `solve` kind maps to `Plan::Solve` through `Need::owning_plan` (`plan.rs` and `needs.rs` in the runner, from #11959), and `owned_by_instance_plan` is derived from it. φ's word checks in `whole_corpus.rs` read only the instance plan's words, and this plan's gates check its own words with `unlisted_words(Plan::Solve, ..)`; `opening-decided-values` is a word of task #11465, outside both plans, so listing it in `built.toml` reds `no_word_of_a_task_outside_the_plans_is_built`, as #11959 decided.

Where the catalogue's entries went:
- **Carried by existing entries (5).** Four are carried by their Last part A twins, which the catalogue calls "same" for every root: `unknown-decided-beside-part-broken-whatever-it-is` by `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown`, `undetermined-presence-left-out-of-solve` by `unknowns/undetermined-presence-in-solve-left-open`, `recursion-levels-count-for-outer-unknown` by `unknowns/solve-across-recursive-instance-left-open`, and `structure-controlled-by-same-solve-unknown` by `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open`. The fifth, `braces-constructor-auto-stays-compile-error`, is carried by `braces/braces-constructor-argument-auto-rejected`; its basis is now Leo's ruling of 2026-12-12 ("All seven stand", point 7), and it runs and passes. Where a twin's table and Last part A differ, Last part A's row stands and the catalogue's cell is kept in `as_written`.
- **Files of their own (46), in eight themes named for the catalogue's parts:**
  - Part 1: `solve-counts` (which constraints count), `solve-left-out` (what cannot be evaluated), `solve-braces` and `solve-answers` (what a solve answers);
  - Part 2: `solve-objectives`;
  - Part 3: `solve-nesting`;
  - Part 4: `solve-searches`;
  - Part 5: `solve-not-built`.
- **The second mixed fixture (12.5).** `solve-searches/discrete-and-real-unknowns-in-one-part-money`, basis PROPOSED.
- **Running "same" entries.** One that runs today and is in neither Last part is left untouched, and its catalogue entry is a file of its own: carrying it would add this plan's words and stop it running until ε₂.

Words were added to an entry's Needs in these cases, and no answer changed:
- `solve-report`, on `solve-objectives/equality-met-as-closely-as-possible`. Its `EqStrict.x` pins the note that the bound is strict. The catalogue's own Needs rule gives that note to `solve-report`, and its Needs line omits the word, so the entry would otherwise be ready at λ and fail on a note η has not built. The entry's `note` says so.
- `result-in-solve`, on `solve-not-built/nondeterministic-result-duty-away-from-the-edge` (12.5).
- `solve-report`, on `solve-left-out/missing-root-parameter-constraint-left-out` (its `check` at `Bracket`) and on `solve-objectives/container-objective-cannot-choose-child-own-unknown` (its `counts_failure` at `Panel/summary` and `Top/summary`), and `groups`, on `solve-objectives/objectives-from-two-places-on-one-solve-refused` (the `task` its failures at `Asm.a.len` and `Asm.y` name). Each form is compared by that word's leaf, and the catalogue's Needs line omits the word. Each entry's `note` says so.

`solve-searches/real-answer-near-zero` keeps its list without `reference`: its reference run is ready once `measure` and `objective` are built, and ζ comes after ε₂.

`nested_point` is used by one entry, `solve-nesting/nested-only-fitting-point`:
- **Marked `"built"`.** `Asm.a.len` 48 mm and `Asm.a/constraint[1]` satisfied. The constraint is marked because, before `nested-point`, `a.len` is none found and the coupling cannot hold.
- **Marked `"unbuilt"`.** The `none-found` row naming the tie.

For Leo at gate θ₁:
- **The open rows of Last part A,** kept `open` with their owners:
  - `trial-infeasibility/input-absent-at-every-trial-left-open`: `M.vents`, `M/constraint[0]`, `M/constraint[1]` and `M/summary`, all #11843.
  - `unknowns/undetermined-presence-in-solve-left-open`: `Asm/auto[b.len]`, #11844, with the catalogue's PROPOSED cell in `as_written`; `Asm/summary`, #11843.
  - `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open`: the final answers of `Asm.x`, `Asm.b` and `Asm.b.len`, #11864, beside their pinned failure "not built yet".
- **The disputed entries,** both under escalation esc-11834-1. No source was rewritten to compile. Each row carries `plan = "solve-on-the-core"`, the field #11959 added under Leo's ruling esc-11834-4, so φ's `nothing_the_instance_plan_owns_is_disputed` does not red on them: φ's output lists them by entry and escalation, and this plan's gates see them through `disputes_of(Plan::Solve, ..)`.
  - `solve-counts/instance-made-through-function-value-taken-whole`, whose source calls a `let`-bound lambda by name. The second output reports "member access not yet supported: .t" with no code.
  - `solve-not-built/nondeterministic-result-duty-away-from-the-edge`, with the made-up `peak_stress`. The second output reports `DimensionMismatch`, "dimension mismatch in comparison: Scalar[m] vs Scalar[kg·m^-1·s^-2]".

**As amended (α₂).** Leaf α₂ turns the catalogue's table "The amendment of 2026-12-15" into files, and changes the runner's vocabulary as Leo's rulings on objectives require. Changed entries are rewritten in place under `solve-*/`, a renamed one keeping its old name in its `provenance`; new entries go under four themes named for the catalogue's Parts 6 to 9, `solve-claims`, `solve-ranks`, `solve-reports` and `solve-default`, with one file per root that must not compile. The corpus files that write `auto(free)` for a value or the tradeoff form change with their entries. Rows the catalogue tagged ASKED are written as Leo answered (section 18).
- **Words.** Added: `rooms-search` (μ₂), `refused-forms` (ψ₁), `path-argument` (ψ₃), `claim` (ψ₄), `decided-below` (ψ₅) and `tracked-sources` (ψ₆). Retired: `cost-forms`, with leaf ν, so a file that lists it fails to load, naming it. The forms `differs_from` and `near_path`, which required it, go with it: the one entry that wrote them, the tradeoff sweep, becomes a single compile error.
- **Forms added**, each requiring its word in `Form::required_words` and answering `not_compared_yet` naming its leaf until that leaf writes the comparison: a part's `ranks`; with `decided`, `settled_by` (`pinned`, `objective` with its rank, `default` with `stretch = { low, high }`); the decision words `objectives-conflict` and `objective-undetermined`, with what each carries (5.8); a compile-warning row (`compile_warning`, with `code`); a `hint` on a constraint's report.
- **Removed**, so that a row naming one is refused by name: `terms`; the note kinds `container-objective-not-applied` and `robustness-floor-applied` (the note kind `strict-bound` stays); the warning `free-took-one`; the setting `cost_margin`.
- **Settings added:** `default_scan_steps`, `default_scan_steps_per_decade` and `default_stretch_ends` (5.10). A default row of the reference is compared within the stated tolerance (5.6, step 1).
- **The path form.** A source that parses only after leaf ψ₂ (a dotted path in braces) is not parsed before `path-argument` is built: the loader does not parse an entry whose words are not built, and if it does today, α₂ makes the parse wait on that word.
- **Existing entries the default touches.** The catalogue's "Last part C. Existing entries the default touches" is a worklist too: α₂ widens each listed entry's candidate list so that it brackets every stretch, and re-pins its answer where Last part C gives a new one (5.6, step 1).

**As built (α₂, #12081).** The keys are again the ones the runner's loader accepts (`tests/corpus_runner/entry.rs`, `expectation.rs`, `decision_form.rs`, `objective_forms.rs`, `relation_forms.rs` and `solve_settings.rs`); each new form requires its word in `Form::required_words` and answers `not_compared_yet` naming its leaf until that leaf writes the comparison.
- **Words.** Six rows of `needs.rs`'s `vocabulary!`, each with its owner and marks: `rooms-search` (μ₂, #12086: `at_or_after_reference`, `search`, `tolerance`, `gates_rows`), `refused-forms` (ψ₁, #12084: none), `path-argument` (ψ₃, #12085: `warns`), `claim` (ψ₄, #12087: none), `decided-below` (ψ₅, #12089: `at_or_after_reference`, `warns`) and `tracked-sources` (ψ₆, #12088: none). Two marks are new. `gates_rows`, on `nested-point` and `rooms-search`: the run with the searches waits for every word but these (`runs.rs::waits_for`), and a row written `nested_point = "built" | "unbuilt"` or `rooms_search = "built" | "unbuilt"` carries one `RowGate`, compared once its word is built (`"built"`) or until then (`"unbuilt"`). `"unbuilt"` goes only on a `none-found` decision for `nested-point` and only on a `not-built-yet` failure for `rooms-search`, and a row gated on both words is refused. The reference leaves out an `"unbuilt"` row. It compares a `"built"` row on `nested-point` whatever is built, since it finds the nested point by listing candidates, but a `"built"` row on `rooms-search` only once that word is built, since the rooms answers need μ₂'s reference side (`RowGate::compared_in_reference`; `runs.rs` then counts the reference's rows as gated on `rooms-search` too). The other remedy, refusing a `rooms_search` row about a root that lists candidates, was not taken: it would forbid the reference's rooms answers, which μ₂ is to compare. Each word's key, `"unbuilt"` form and reference rule sit in one table, `expectation.rs::ROW_GATES`, and a test holds that table to the `gates_rows` mark. `warns`, on `path-argument` and `decided-below`: the words whose leaves raise a compile warning of the second output, the only words a compile-warning row may name.
- **What settled a value, and a part's ranks (section 15, point 8).** With `decided`, `settled_by` is `{ by = "pinned" }`, `{ by = "objective", rank, line? }` or `{ by = "default", stretch? = { low, high } }`; as a carried key it requires `solve-report`. A part's ranks are a row at `<root>/solves`: `ranks = { part = [<the unknowns' value paths>], ranks = [{ terms = [{ writer, line, sense, in_braces_of? }], did }, ...] }`, the ranks in order, `sense` `minimize` or `maximize`, `did` `narrowed`, `flat`, `not-reached`, `conflict` or `undetermined`. A part with no unknown, no rank or a rank with no term is refused. `ranks` requires `objective`.
- **The two decision words of a written objective (5.8, D16).** `objectives-conflict` carries `conflict = { rank, objectives = [{ writer, line }] }`, which names at least two objectives (fewer is refused, naming `conflict.objectives`), and `objective-undetermined` carries `undetermined_term = { rank, term, cause }`. Each word requires `objective`, and what it carries requires `solve-report`.
- **Compile rows.** `compile_warning = "<text>"`, with `code?` and a required `raised_by`, which is `path-argument` or `decided-below` and which the entry must need. "No error and no warning" is `compile = "no-warning"` with the same `raised_by`. `code` is accepted beside `compile_warning` and `compile_error` only. `compile_step.rs` reports each warning row as not compared yet, naming #12085 or #12089, until that leaf writes the comparison; a `no-warning` row also needs no error, as `compile = "ok"` does. `not_parsed = "<text>"` takes no path and needs no word: `compile_step.rs` meets it exactly when the second output refuses the entry file as `SourceRefusal::NotParsed`, and the validity test requires the file not to parse. `solve-claims/call-form-claim-by-path-does-not-parse` is ready on it and passes.
- **The hint, the problem and identity.** `hint = [{ unknown, decided_in?, claim_line }]` on a constraint, `[]` for a report that carries no hint, requires `decided-below`; `problem = { unknowns }` requires `claim`; `identical_to = "<path>"` and `not_identical_to = "<path>"` require `path-argument`.
- **The reference's default rows (5.6, step 1; D15).** `by_halving = true` on a `[[candidates.unknown]]` list marks a real unknown the default chooses. In the reference run, a row about a root that holds such a list and that pins a number is compared within the tolerance of the reference's stretch finder (`row_placement::Comparison::WithinHalvingTolerance`), by ζ (#11842), and is a mismatch naming ζ until ζ writes that comparison. A marked list requires `objective`. `candidates_line.holds` gains `yes-by-halving`.
- **Settings.** `default_scan_steps`, `default_scan_steps_per_decade` and `default_stretch_ends` (counts) join the one closed list of 5.10's keys. `stopped_by = { setting = "path_depth", value }` names the instance layer's path depth, which can end a search too, and is not a solve setting.
- **Parse (section 15, point 10).** `parse_check::ParseExpectation::of(entry, built)` is the one predicate of what parse an entry's sources owe: `Parses`; `PurposeBlanked` (the entry applies a purpose and `grammar-purpose` is unbuilt); `NotYet` (the entry needs `path-argument` and it is unbuilt, so no check parses it: ψ₂'s dotted path in braces has no word, and between ψ₂ and ψ₃ the source would parse and be compiled before the second output reads a path argument); and `Refused` (a `not_parsed` row). `validity.rs` reads it for every source, and `scenario_corpus::scenario_entries`, which C1, C2, C3 and C6 use, leaves out a `NotYet` entry beside a disputed one.
- **Removed**, each refused by name (`loader_refusal::each_name_the_amendment_removed_is_refused_by_name` and `needs::the_retired_word_cost_forms_is_refused_by_name`): the word `cost-forms`; a decision's `terms` and `warnings`, refused by one check on the decision's raw table, read before its closed keys, that names the key, what it held and what stands for it (`settled_by`; for `warnings`, nothing: no decision carries a warning); the note kinds `container-objective-not-applied` and `robustness-floor-applied`, with a note's `objective` and `task`, which only the first used, so a note is `{ kind = "strict-bound" }`; the setting `cost_margin`, in `[settings]` and in a row's `settings`; and the rows `differs_from` and `near_path`. No corpus file used any of them when they were removed, and `waiting.toml` has no row for #11850.
- **Words added to an entry's Needs beyond its catalogue line,** no answer changed, each entry's `note` saying so:
  - `decided-below`, on `solve-ranks/braces-objective-ranks-as-its-writers`. Its row "Asm8, compile: no error and no warning" is `compile = "no-warning"` about ψ₅'s warning, which requires the word.
  - `objective`, on `solve-reports/limit-that-holds-gives-no-hint`. Its lists are by halving, and a halved list requires the word, which the catalogue's Needs rule gives to the reference's side of the default.
  The thirteen files outside the `solve-*` themes that Last part C lists and that lacked `objective` gain it as that part directs, so each waits for ζ.
- **An answer kept as prose, not as a row.** `solve-default/free-auto-type-argument-and-placement-forms-type-argument` pins only its compile outcome (`compile = "ok"`). The catalogue's row for its file `BearingAssembly`, "the type argument: `GasketSeal`", the first of the two candidates by fully qualified name, is kept verbatim in the entry's `not_pinned`. No row form reads the type a type argument resolves to, and `Bearing` holds no member of `T` whose value would show it. No leaf of this plan adds that form: the compiler resolves a type argument (section 3, "Type arguments written `auto`"), and ψ₁ (#12084), whose word the entry needs, compares only that the form is not refused.
- **Disputes.** None. Every new or changed source that the whole-corpus scenarios compile does what the catalogue expects (an expected error may still be missing, as those scenarios allow), so `disputed.toml` holds only α's two rows under esc-11834-1.

### 5.12 The scope by the switch, row by row

The table Leo was shown on 2026-12-12, with the counts taken again on 2026-12-13 over the 1,316 tracked `.ri` files outside the corpus (212 written `auto`s in 131 files), and four rows the first table did not have. Amended on 2026-12-15: the rows marked so were counted at main `54147859b3`, over the 1,331 tracked `.ri` files outside the corpus (1,610 in all), comment lines left out and each written occurrence counted once, by the seat each row names; each says under which rule it was counted.

| Kind of problem | In tracked sources outside the corpus | Built by |
|---|---|---|
| Real-valued unknowns of one owner, with their objectives and the default | 133 `auto`s (2026-12-13) | λ for the objectives, rank by rank; μ for the default of one unknown; μ₂ for several tied |
| The same, where an objective presses on a strict bound | 17 of the 32 files with an `auto` and an objective write a strict inequality; eight were read and are of this kind | λ: a value just inside the bound |
| The same, where an objective runs to a side no constraint bounds | at least two test fixtures | λ: "none found", naming the range setting. These change from a value today to no value, and go on the list of sources to change at the switch |
| Boolean, integer and enumeration unknowns | 25 (22 boolean, 2 integer, 1 enumeration) | κ₂ |
| Discrete and real unknowns in one part | 2 fixtures | ξ. The `Money` twin (`tests/prd-gate/fixtures/discrete_mixed_money.ri`) answers 3.0 with no margin, where the old engine gives 3.06 (amended 2026-12-15) |
| A count that is an unknown | none; 4 in the corpus; the contract's Example 4 | κ₂ |
| Unknowns written at the use site | 19 arguments of a sub | γ₁, with the searches |
| Connector parameters | 13 | the same |
| An unknown of another type | 3: a text, a structure, a sketch's seed | κ₂: the value an `==` pins, or "none found" |
| A constraint or objective over a measured shape or an FEA result | 7 definitions (1 example, 6 fixtures) | υ, which waits on #10611 |
| Pose unknowns, `at auto` | 23 placements | φ, which waits on #10611 |
| Nesting that the outer search can follow | corpus only | λ |
| Nesting whose only fitting point cannot be found by trying values | corpus only | "none found" naming the tie at first; τ |
| An unknown inside structure that another unknown of the same solve controls | 1, in the corpus | the failure "not built yet" (δ); the decision task of section 11 |
| Pose and real unknowns in one part | none | the same |
| `auto(free)` (amended 2026-12-15; seat removal-sources; counted as every `auto(free)` in code, by its site) | 49: 45 for a value, in 24 files; 3 type arguments, in 3 files; 1 placement, `at auto(free)` in a grammar fixture | the value form is refused by ψ₁ on the second output, and the 45 change at the switch (ψ₆ lists them); the 3 type arguments and the placement are unchanged (Leo, 2026-12-15, "Keep both as they are"), the placement φ's. The 49 are written `auto`s already counted in the rows above |
| Type arguments written `auto` | 15 | not this plan |
| Claims by path (amended 2026-12-15; seats design-claim and removal-sources; counted as written paths in a sub's braces, and claim lines the rulings call for) | none writes a path. At the switch the two whole-model examples gain 3 claim lines at depth one (`examples/whole_model_cost_min.ri`, `examples/whole_model_joint_drive.ri`) | ψ₂, ψ₃, ψ₄; ψ₅ for the reports |
| Objectives from several writers on one solve (amended 2026-12-15; seat removal-sources; counted as a container's objective over a child's own unknown, and an objective in a sub's braces) | 5 files of the first kind: 3 lose their subject (`examples/objective_inheritance.ri`, `crates/reify-cli/tests/fixtures/explain_inherited.ri`, `tests/prd-gate/fixtures/objective_inherit_ambiguous.ri`) and the 2 whole-model examples gain claim lines; 1 of the second, `tests/prd-gate/fixtures/subbody_objective_ignored.ri`, whose objective reads no unknown (the compile error E0) | ζ for the ranks; ψ₅ for the reports |
| Several tied real unknowns that no objective reads (amended 2026-12-15; seat design-default, from the census of the objectives sitting, not counted again; counted as parts of two or more such unknowns no `==` pins) | 1 tracked example, `AutoFreeMulti` (`examples/integration_corner_cases.ri`), written `auto(free)` today | μ₂; the failure "not built yet" naming μ₂ until then (5.4) |
| `Money` objectives, with no margin (amended 2026-12-15; seat removal-sources; counted as a `Money` objective in a definition with an inequality) | 11 objectives in 9 files | λ: an objective like any other, just inside a strict bound where it presses on one |

The rows of written `auto`s add to 212: 133, 25, 13, 23, 15 and 3. Leaf ρ's sweep is the check on this table: it finds what the counts cannot, such as a tracked solve that needs something no row names.

### 5.13 What changes in the documents

Three leaves make the changes below. **χ₁** lands at once and makes the changes that restate a ruling; it landed on 2026-12-13 (#11861, merged `b7c3f0a143`). **χ₂** follows gate θ₁ and makes the ones marked "after θ₁", which carry a statement the specification still marks PROPOSED, in the words Leo rules there. **χ₃** (added 2026-12-15) lands at once and makes the changes the objectives rulings call for, in the block "χ₃" at the end of this section; where it replaces text χ₁ landed, the χ₁ row says "Overtaken by χ₃". What the objectives rulings leave PROPOSED in the specification is not χ₃'s: the block "χ₂, after θ₁" after it gives those statements to χ₂. The wording of χ₁'s and χ₃'s rows is fixed here so that Leo approves it with this PRD; the leaf does not escalate unless it must depart from it. Each change to Part A of the contract is recorded as the contract's amendment log requires: a marker at the changed text, a bullet in Part C, and a row in the log.

**Contract section 8.**

| Where | Now | After |
|---|---|---|
| One solve per coupled group, second paragraph | "key the node "by solve unit, which is one template scope OR a merged cross-scope cluster, never by scope alone"" and what follows on a cluster re-forming | a sentence after it: "Since Leo's ruling of 2026-12-12 a group lies within one owner, so no cluster crosses scopes; a group is named by its first unknown." |
| How a solve runs, second bullet | "Before that it reads declarations, source, and what its instance is given from outside: its arguments." | "Before that it reads declarations, source, and what it is given from outside its instance: the arguments, and the names of the writer of its braces, that its constraints can read. What it is given that depends on its own answer is a cycle, and is reported." After θ₁: whether what the objectives the solve uses can read from outside its instance is given too (specification 1, "Given", PROPOSED; reworded on 2026-12-15, since an objective now reaches only what its owner decides). |
| How a solve runs, third bullet | "Its **result** is a map from each unknown to its value." | "Its **result** gives each unknown it owns a decision: its value, or the reason it has none." |
| How a solve runs, fifth bullet | "**A failed solve** is a stored result. Each unknown it owned is then undetermined, with that cause." | "**A solve that decides nothing for an unknown** still answers a value: that unknown is undefined, with the solve's reason. One part of a solve's unknowns with no answer does not take the others with it." The two sentences that follow it stay. |
| Who decides an unknown, "Written in a definition" | "it is decided inside each instance of that definition, by the constraints inside that instance" | "it is decided inside each instance of that definition, by the constraints inside that instance that the source lets it affect" |
| Who decides an unknown, "Written at the use site" | "Every constraint inside that instance whose verdict depends on the result, through any chain of reads, bears on it." | "Every constraint inside that instance that the source lets the unknown affect counts for it: its expression, whether it exists, or another unknown it reads. It is decided from the source, before anything runs." |
| Who decides an unknown, "What counts as inside an instance" | "An instance that an argument's expression makes is not inside the instance that receives the argument", with "Leo ruled so on 2026-12-01 (Part C)." | the sentence stays, and after it: "The same holds for an instance that a `let` or a constraint written in a sub's braces makes: it is the writer's, by where its text is. Leo ruled so on 2026-12-09 (Part C)." |
| How groups are formed, first rule | "the solve reads the guard through its view and leaves out what is absent" | "the solve leaves out what is absent, and answers each part that is then independent on its own". After θ₁: which guards it reads before its first trial. |
| How groups are formed, third rule | "**Groups whose problems depend on each other's unknowns are one group.** If the plan misses that, and working each out then needs the other's answer, the two are a loop" | "**Unknowns of different owners are never one group.** Each instance decides its own unknowns from what it is given, and a group lies within one owner. Where two solves each need the other's answer before either can try anything, the two are a loop" The rest of the paragraph stays. |
| What the contract does not decide | the heading, its introduction and six items | (Landed; its first sentence is overtaken by χ₃.) "**What the contract left to the solve design, and where each now stands.** How an objective reaches unknowns it was not written beside, and what governs a group that spans a child with an objective of its own: three cases are built and the rest is the objectives design's (task #11678). A recursion: no special rule; a level is an instance like any other. A group's size: no limit, and never a simplified problem; what bounds a solve is its solver's settings. A constraint whose guard reads an unknown: present or absent in each trial, and judged by the trial. An unknown inside structure that another unknown of the same group controls: the failure "not built yet", until Leo decides the next steps of solving power." |
| What the kept solvers lack | the paragraph | "**What the kept solvers lacked for this** is built by `docs/prds/solve-on-the-core.md`: searches driven through trials that start from points derived from the problem, hand back their best point, and try integers for a count. One problem that mixes pose and real unknowns answers "not built yet"." |

**Contract section 9.** "a failure, with a structured description: a kernel error, a failed solve, a body's own limit;" becomes "a failure, with a structured description: a kernel error, a body's own limit;" with the sentence after the list: "A solve that decides nothing is not a failure (section 8)."

**Contract Part B, Example 11.** "decided once, at that call, by everything inside the creator that reads the result" becomes "decided once, at that call, by every constraint inside the creator that the source lets it affect".

**Contract Part C and Part E.** A bullet under "Also ruled in discussion" for the rulings of 2026-12-08 to 2026-12-13, pointing at the specification's Part 6 and not restating it. The bullet "The solve design" under "Left to later designs" is replaced by what is left: the objectives design, the next steps of solving power, and a solve's way of saying it meets the tighter rule of determinism (landed; χ₃ removes the objectives design from it). In Part E the row "Coupled scopes" reads "Never one problem; an unknown written at the use site is how a writer has two chosen together".

**Language specification.**

| Section | Change |
|---|---|
| 2.9, strict `auto` | "If the system cannot determine a unique best resolution, strict `auto` is an error." becomes "If several values are equally good, a strict `auto` has no value, and two of them are reported." |
| 2.9, the second of the two more placements | the reason "The `auto` would be in the parent's text while the member is the sub's, so it would have no single owner." is removed for the constructor argument; the sentence says the placement is not accepted yet |
| 8.9, resolution order | "Resolution does not cross recursive instance boundaries." is deleted. "Each instance resolves its own `auto` parameters independently." stays |
| 8.9, the three categories | 1: a candidate that violates a constraint that counts is turned down, and a constraint the unknown cannot affect is checked against the result and reported. 2: "Resolution failure. Propagates as indeterminate" becomes "the unknown has no value, with the constraints that stopped it named". 3 keeps its sentence and gains: "A candidate whose trial runs into the limit on the depth of a path is turned down." |
| 9.3, strict | "If not, resolution failure with diagnostic." becomes "If not, the unknown has no value and the report says why." |
| 9.3, which commands resolve | after the sentence on a strict `auto` bounded on one side: "An objective that presses on a strict bound gives a value just inside it. An objective that runs to a side no constraint bounds gives no value." |
| 9.3, tiebreaking rule | deleted for a plain `auto`; for `auto(free)` it says that one of the equally good values is taken and a warning says so. Overtaken by χ₃ |
| 10.5 | Withdrawn on 2026-12-15 (it was χ₂'s: a note, after θ₁, on a container's objective and on an objective in a sub's braces). The rulings answer both, and χ₃ rewrites the section |
| 10.6 | step 2, "Treat resolved leaf scopes as fixed.", becomes "An inner instance decides its own unknowns from what it is given, afresh under each value an outer instance tries." "Bottom-up is an approximation when scopes are coupled." becomes "That nesting is the meaning, not an approximation." |
| 10.8, subtree and whole-model cost | a note that on the new engine a parent's objective over a child's own unknown is refused until the objectives design rules, and that the fixed cap on a merged problem has no successor: nothing is simplified. Overtaken by χ₃ |

Section 10.7 was left to the objectives design and is rewritten by χ₃. The rows for 9.3's two sentences on an objective at a bound, and for 2.9 and 9.3 on `auto(free)`, restate rulings and are χ₁'s; χ₃ removes `auto(free)` for a value from both sections. By the instance plan's decision D5, which Leo ruled, the language specification is amended ahead of the switch, and until the switch it describes in these places an engine that is not the one running.

**Instance plan, section 5.6.** Items 3, 8 and 9 are restated as the rulings have them, and the tag "real" is replaced by this PRD's words. Its section 5.4 gains a sentence: how far a constraint is from holding is a node beside the constraint, which this PRD adds, and the verdict stays as that section has it.

**χ₃: what Leo ruled of objectives** (added 2026-12-15). Each "Now" is the text at main `54147859b3`, found by string search in its document; the leaf re-finds it at its own commit. In the language specification nothing is anchored in these places (no `sc-anchor` line in 2.9, 8.7, 9.3 or 10.4 to 10.8), so `scripts/spec-anchor-lint.sh` owes no tombstone; the headings of 10.5 and 10.7 stay for their links. The language specification's 9.3 sentence on a strict `auto` bounded on one side, and its 8.9 category 3, are not touched: Leo put both at gate θ₂ on 2026-12-14 (escalation esc-11874-3). As with χ₁, the language specification is amended ahead of the switch (the instance plan's decision D5), and until then describes in these places an engine that is not the one running.

*Language specification, 2.9.*

| Where | Now | After |
|---|---|---|
| the opening of the list | "`auto` and `auto(free)` are valid only where an `auto` is the whole value of something the source declares:" | "`auto` is valid only where it is the whole value of something the source declares (`auto(free)` is not accepted for a value; see "`auto` is strict" below):" |
| the second item | "- an argument of a sub, in its braces (`sub b : Bearing { bore = auto }`) or in its call form," | "- an argument of a sub, in its braces (`sub b : Bearing { bore = auto }`) or in its call form. In the braces the parameter may be named by path through the sub's own subs, to any depth (`sub m : Mid { leaf.t = auto }`, §8.7); a path in the call form is not accepted yet," |
| whose an `auto` is | "Each such `auto` is one unknown per instance of the declaration, and it belongs to the instance of the definition whose text contains it." | the sentence stays, and after it: "So an `auto` written as an argument, by name or by path, is its writer's: the sub that receives it decides nothing for that parameter, and everything inside the writer that the unknown can affect counts for it and is used for it, the receiving sub's own constraints and objectives among them (§10.5). A decision moves in no other way: it is never handed down, and never taken by reading it. Where more than one definition writes an argument for the same parameter of the same instance, the one written furthest out holds, plain or `auto`, and what it replaces decides nothing in that instance. A path through a sub under a guard compiles. Where a sub on the path is absent, the built-in verdict on the arguments of the sub the braces are written on is violated, and says to write the assignment under the same guard; written so (`leaf.t = auto where has_leaf`), nothing is given where the sub is absent, and there is no unknown." |
| the modes, heading | "**`auto` modes:**" | "**`auto` is strict:**" |
| the modes, the free one | "- **Free `auto`:** Explicit opt-in for exploration. Returns a feasible solution and triggers a warning that the result is not uniquely determined." | "- **`auto(free)` is not accepted for a value.** A `param` default, a typed `let`, an argument, a constructor argument or a connect parameter written `auto(free)` is a compile error. Where several values are equally good, the writer adds a constraint or an objective. Two forms keep the word: a type argument, `Bearing<auto(free): Seal>`, where the compiler takes the first candidate by fully qualified name and warns (§3.9, §9.3); and a placement, `at auto(free)`." |
| the example | "param wall_thickness : Length = auto(free)     // Free -- exploration mode" | deleted |

*Language specification, 8.7, the table of what a specialization body may hold.*

| Where | Now | After |
|---|---|---|
| Parameter assignments | "`thickness = 3mm`, optionally guarded: `t = 6mm where thick`. An argument written by the parent; under a false guard the parameter takes its default. `bore = auto` gives the parent an unknown (§2.9)" | "`thickness = 3mm`, optionally guarded: `t = 6mm where thick`. An argument written by the parent; under a false guard the parameter takes its default. `bore = auto` gives the parent an unknown (§2.9). The parameter may be named by path through the sub's own subs, `leaf.t = 4mm`: every hop is a single sub and the last name is a parameter. `leaf.t = auto` gives the parent that unknown at any depth, and the sub it names decides nothing for it. Where a definition in between writes an argument for the same parameter, the one written furthest out holds. Where a sub on the path is absent, the verdict on the arguments of this sub is violated: write the assignment under the same guard" |
| `minimize` / `maximize` | "Recorded as objectives of the instance. What they do is the objectives design's (task #11678; §10.5–10.8)" | "An objective of the sub's instance, written by the parent. It is used for every unknown of the sub's instance, and of the parent, that can affect it, and it ranks as the parent's: before the objectives the sub's own definition writes (§10.5)" |

*Language specification, 9.3* (the free half and the tiebreaking rule only).

| Where | Now | After |
|---|---|---|
| the free mode | "- **Free `auto`:** Returns a feasible solution, warns about non-uniqueness." | "- **`auto(free)`** is not accepted for a value (§2.9). As a type argument it keeps its meaning (§3.9 and the tiebreaking rule below)." |
| tiebreaking rule | "**Tiebreaking rule:** For `auto(free)`, when several values are equally good, one of them is taken and a warning says so. A strict `auto` takes none (§2.9)." | "**Tiebreaking rule:** When several values are equally good, an `auto` takes none: it has no value, and two of them are reported (§2.9). A type argument written `auto(free)` is the one exception: the compiler takes the first candidate by fully qualified name, and warns." |

*Language specification, 10.4.*

| Where | Now | After |
|---|---|---|
| several objectives | "**Multi-objective:** Weighted sum is the default. Lexicographic ordering is an explicit extension. Pareto exploration is a tooling concern, not a language-level construct." | "**Several objectives:** objectives come in ranks, the user's before the used part's (§10.5). Within one definition, objectives of one sense and one dimension are added into one sum. A rank that holds a `minimize` beside a `maximize`, or objectives of two dimensions, keeps the candidates that are best for every objective in it at once; where there are none, the unknowns that rank would choose have no value, and the report says the objectives conflict and names them. Lexicographic ordering within one definition stays an explicit extension. Pareto exploration is a tooling concern, not a language-level construct." |

*Language specification, 10.5, the whole section.* Now: from "Optimization objectives are scoped to the containing entity. Narrowest scope wins." to the end of its example (`// No local objective -- inherits system-level`). The heading stays. After:

> An objective chooses only among unknowns whose owner it is inside (§2.9 says whose an unknown is). It is used for every such unknown that can affect it, by any route, the answer of a solve below included, as a constraint inside counts. Nothing is inherited: a sub that writes no objective does not take its container's. Nothing is taken by reading: an objective that reads a value decided below it does not decide that value.
>
> A container that is to choose a value below it takes the decision, by writing `auto` for it in the sub's braces, by path at any depth (§8.7):
>
> ```
> structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
> structure def Mid  { sub leaf : Leaf }
> structure def Top {
>     sub m : Mid { leaf.t = auto }      // Top decides leaf.t
>     minimize self.m.leaf.mass          // 3mm
> }
> ```
>
> Without the line in the braces, `Top`'s objective can choose nothing. That is a compile error, which names each unknown the objective reads and the line that would take it. An objective that reads an unknown decided below beside unknowns it can choose is a warning that names the line. An objective that reads no unknown anywhere is a compile error. A constraint that reads an unknown decided below only checks it.
>
> Where objectives from several definitions bear on one unknown, the one written by the user of a part comes before the part's own, and one written in a sub's braces counts as its writer's. Each chooses only among the candidates the earlier ones leave with exactly the same value. Objectives of one rank are combined as §10.4 says.

*Language specification, 10.6.*

| Where | Now | After |
|---|---|---|
| step 3 | "3. Resolve `auto` parameters in parent scopes using parent's objectives." | "3. Resolve the parent's own unknowns, those it writes by name or by path, using every objective inside the parent that they can affect, the parent's before its parts' (§10.5)." |

*Language specification, 10.7.* The heading and the paragraph on `@solver_hint` stay.

| Where | Now | After |
|---|---|---|
| the default | "If no objective is specified, the default objective applies (provided by the standard library); a purpose never supplies one, since it only checks (§4.4). Expected default: robustness-oriented -- among feasible values, prefer those maximizing distance from constraint boundaries (centrality in the feasible region)." | "The default chooses a real-valued unknown only where no objective the solve uses reads it directly; an unknown such an objective reads and leaves with several values has no value, and two are reported. A purpose never supplies an objective, since it only checks (§4.4). For one such unknown, with the others held, the default is the midpoint of the widest unbroken stretch of values that fit. An `==` is met first and never ends a stretch; a `!=` ends one; a strict and a non-strict bound give the same default. Two widest stretches of equal width leave the unknown with no value, and both midpoints are reported. A stretch that ends only at the edge of the range a search looks in gives no value, naming the missing bound. The default never ranks two candidates that differ in an integer, boolean or enumeration unknown. For several such unknowns tied together, the default is the candidate whose smallest room (how far one unknown can move alone before the candidate stops fitting) is largest, then the next; rooms of different dimensions are never compared." |
| legibility | "**Legibility:** Designer can always query what objective governs a given `auto` resolution." | "**Legibility:** Designer can always query what objective governs a given `auto` resolution: a solve's result records the objectives it used, rank by rank." |
| override | "**Override:** Any scope can override with a local `minimize`/`maximize`." | "**Order:** an objective written by the user of a part comes before the part's own, and one written in a sub's braces counts as its writer's (§10.5). A written objective narrows the choice first; the default chooses only what no objective reads." |
| conflicting objectives | "**Conflicting objectives:** Two objectives in the same scope that conflict without weighting = error. Designer must combine into weighted objective or establish lexicographic priority." | "**Conflicting objectives:** a `minimize` beside a `maximize`, or objectives of two dimensions, in one rank conflict only where no candidate left is best for all of them at once; the unknowns that rank would choose then have no value, and the report names both (§10.4)." |
| see also | "**See also:** a `Money`-dimensioned objective gets a dedicated robustness floor by default, plus the `cost_robustness_tradeoff` dial to override it -- see §10.8." | deleted |

*Language specification, 10.8.* The section keeps: `cost(...)` and `self.descendants` as reads, with the paragraph on `cost(<collection-expr>)`; the paragraph on a `Costed` scope's `minimize self.line_cost`; the paragraph "Known limitation (#5835)", which describes the old engine until the switch; and "Deferred capabilities". It loses the merged problem, the margin and the tradeoff form.

| Where | Now | After |
|---|---|---|
| the heading | "### 10.8 Cost Objectives and the Robustness Floor" | "### 10.8 Cost Objectives" |
| `cost(...)` as a read, last sentence | "Bound to a plain expression (e.g. via `let`), `cost(...)` is purely observational: it is intended to read already-resolved child cost (subject to the resolution boundary below) and does not by itself put a parent objective in joint control of child `auto` parameters -- that distinct, separately-gated capability is described under "Subtree / whole-model cost" below." | "`cost(...)` is a read like any other: an objective over it chooses only what its owner decides (§10.5), as "Subtree / whole-model cost" below says." |
| whole-model cost | the paragraph that begins "**Subtree / whole-model cost.** A parent's `minimize cost(self.descendants)`, written INLINED in the `minimize`" | "**Subtree / whole-model cost.** A parent may minimise the cost of its parts: `minimize cost(self.descendants)`. Like any objective it chooses only the unknowns whose owner it is inside (§10.5), so each quantity it is to choose is claimed in the parent: in the sub's braces by name or by path (`sub plate : Plate { quantity_produced = auto }`), or as a constructor argument one level down (`sub plate = Plate(quantity_produced: auto)`). Nothing is merged. The parent's solve chooses the claimed unknowns, and an unknown left to a part is decided by that part, afresh under each value the parent tries (§10.6). An aggregate named first (`let subtree = cost(self.descendants)`, then `minimize subtree`) is the same objective, since a `let` is transparent. There is no cap on the number of unknowns, and nothing is approximated. With no claim the objective can choose nothing: that is the compile error of §10.5, naming each part's unknown and the line to write." |
| the new engine | "**On the new evaluation engine**, a parent's objective over a child's own unknown is refused until the objectives design (task #11678) rules, and the fixed cap on a merged problem has no successor: nothing is simplified." | deleted (the paragraph above says it) |
| the margin | the two paragraphs that begin "**The robustness floor.**" and "Applying the floor is loud, not silent" | one paragraph: "**A `Money` objective is an objective like any other.** No margin is added. A margin is written in the constraint where it is wanted, and an objective that presses on a strict bound gives a value just inside it (§9.3)." |
| the tradeoff form | the four paragraphs that begin "**The `cost_robustness_tradeoff` override.**", "Malformed calls report a diagnostic, never a panic", "Two qualifications on those anchor names." and "The derivations behind both qualifications" | one sentence: "`minimize cost_robustness_tradeoff(...)` is not accepted: it is a compile error." |
| "Deferred capabilities", its parenthesis | "(A fourth, subtree/whole-model cost, was originally scoped here too; it has since landed -- see "Subtree / whole-model cost" above.)" | "(A fourth, a parent's objective over its parts' cost, is "Subtree / whole-model cost" above.)" |

*Language specification, appendix 18, row 18.*

| Where | Now | After |
|---|---|---|
| the row's notes | "`Money`-dimensioned objectives get a robustness-floor default plus the `cost_robustness_tradeoff(cost_expr, lambda)` override (§10.8); subtree/whole-model cost (joint parent/child coupling) has since landed too (§10.8)," | "`Money`-dimensioned objectives are objectives like any other (§10.8); a parent's objective over its parts' cost chooses what the parent claims (§10.5, §10.8)," |

*Contract, section 8* (Part A: each change gets a marker, a bullet in Part C and a row in the amendment log).

| Where | Now | After |
|---|---|---|
| Who decides an unknown, "Written at the use site" | "**Written at the use site**, it is the creator's decision: it belongs to the instance of the definition whose text contains it." | "**Written at the use site**, by name or by path through subs to any depth (`sub m : Mid { leaf.t = auto }`), it is its writer's decision: it belongs to the instance of the definition whose text contains it, and the instance that receives it decides nothing for that parameter. A decision moves in no other way: it is never inherited, and an objective above never takes it by reading it." |
| What the contract left to the solve design (in section 8; the amendment log's row of 2026-12-13 quotes the same words and stays) | "How an objective reaches unknowns it was not written beside, and what governs a group that spans a child with an objective of its own: three cases are built and the rest is the objectives design's (task #11678)." | "How an objective reaches unknowns it was not written beside, and what governs a group that spans a child with an objective of its own: an objective inside an unknown's owner is used for it, as a constraint inside counts; objectives are ranked, the user's before the used part's; nothing is inherited, and nothing is taken by reading; a container takes a decision below it by writing `auto` for it by path (`docs/solve-specification.md` 2.2 and 2.8)." In the citation that closes the paragraph, "2026-12-09, "Its own design, soon";" becomes "2026-12-13, "Claim by path", "Like a constraint" and "User before used";" |

*Contract, Part C.*

| Where | Now | After |
|---|---|---|
| "Also ruled in discussion", a new bullet after the one that begins "**Sentences that task #11861 left stale**" | (none) | "- **Objectives on the new engine** (section 8) were ruled from 2026-12-13 to 2026-12-15, in the design sitting of task #11678 and in the session that amended `docs/prds/solve-on-the-core.md`. `docs/solve-specification.md` Part 6 records each ruling in his words, with the option as put to him and the answers shown; this bullet does not restate them. Section 8 rests on "Claim by path", "Like a constraint" and "User before used" (2026-12-13), and on "The outermost line holds" and "Checked when evaluated" (2026-12-15)." |
| "Left to later designs", the bullet "Solving, after the solve design" | "the objectives design (task #11678); the next steps of solving power (task #11864);" | "the next steps of solving power (task #11864); a claim in a call's arguments and a claim through a collection (the decision task the amendment of 2026-12-15 filed for both);" |

*Contract, Part E.*

| Where | Now | After |
|---|---|---|
| Coupled scopes | "Never one problem; an unknown written at the use site is how a writer has two chosen together" | "Never one problem; an unknown written at the use site, by name or by path, is how a writer has two chosen together" |

*Instance plan* (`docs/prds/instances-on-the-core.md`).

| Where | Now | After |
|---|---|---|
| 5.6, "What must be true", item 4 | "4. The solve design can let a container decide a sub's unknown without this crate changing. A value has no container, so an instance a constructor call made, or a value opened, cannot be reached that way." | "4. (Withdrawn on 2026-12-15.) A container decides a sub's unknown at any depth by writing `auto` for it by path in the sub's braces (Leo, 2026-12-13, "Claim by path"), and this crate carries the path argument and lists the claimed unknown at its writer (`docs/prds/solve-on-the-core.md`, leaves ψ₃ and ψ₄). A claim in a call's arguments is not accepted yet (Leo, 2026-12-15, "Later, with a task"); a value at depth one is claimed by its constructor's argument, `Leaf(t: auto)`." |
| 5.7, the table of what a sub's braces may hold, the row `minimize`, `maximize` | "recorded in the instance's `problem` as an objective; what it does is the solve design's" | "a member of the sub's instance, recorded in its `problem` as an objective; it ranks as its writer's (`docs/solve-specification.md` 2.2)" |

χ₃ appends to the contract's amendment log, so it rebases on any branch that does: on 2026-12-15, `task/10573` and `task/10574`.

**χ₂, after θ₁: the PROPOSED statements of the objectives rulings** (added 2026-12-15). Each row below is a statement the specification marks PROPOSED, so χ₃ does not write it. Leaf χ₂ writes it after gate θ₁, into the language specification, in the words Leo rules there; the text in each row is the lean it is put to him with. χ₃'s sentences in the same places are complete without them.

| Where | After θ₁ | Specification |
|---|---|---|
| Language specification 2.9, the placements refused | "Two more placements are compile errors:" becomes "Three more placements are compile errors:", with a third item after the one that ends "it is an argument written by the parent (§8.7).": "- By path, an `auto` for anything but a parameter reached through single subs. A hop that is a `let`, a value held in a `let` or a parameter, or a port is an error, and so is a last name that is a `let`: a `let` cannot be set from outside (§4.7), so a definition keeps a decision to itself by writing `let x : T = auto` and opens it by writing a `param`. A hop that is a list or keyed collection is not accepted yet: name the subs. The same holds for a plain value by path (§8.7)." A hop that is a `priv` sub is an error of this plan's (decision D18; leaf ψ₃ builds it); the specification's 2.8 does not name it, so θ₁ brings it with that section | 2.8, "What a path names"; Part 5, point 16 |
| Language specification 8.7, the row on parameter assignments | at the end of χ₃'s text: "Two assignments to one name or path in one body: a warning, and the first wins (§4.9)" | none: decision D19, this plan's, brought with 2.8 |
| Language specification 10.4, several objectives | after χ₃'s sentence "Within one definition, objectives of one sense and one dimension are added into one sum.": that objectives of one rank are added into one sum across writers, and that "best for every objective" in a rank is best for every such sum | 2.2, "Within a rank"; Part 5, point 22 |
| Language specification 10.5, the reports | after χ₃'s sentence "A constraint that reads an unknown decided below only checks it.": "When it is violated or cannot be evaluated, its report names the unknown and the line that would claim it." | 2.8, the bullet on a constraint; decision D20 |
| Language specification 10.7, legibility | after χ₃'s "records the objectives it used, rank by rank": "and what settled each value" | 2.3, "Decided", the form |

## 6. When a test contradicts a ruling, and how the text is settled

"Escalates" means the task raises an escalation to Leo through the orchestrator. In every route the leaf goes on with the rest of its work.

- **A ruling of Leo's** (specification Part 6, and every statement of Parts 1 and 2 marked ruled or ruled as shown). A leaf never changes one and never weakens a test to fit the code. If the work shows one cannot stand, the leaf puts the model on the list of disputed entries, escalates with the evidence and the question, and proposes no rewrite.
- **A PROPOSED statement of the specification.** A leaf builds it as written. If the model it is tested on cannot pass, or two entries cannot both pass, the entries go on the disputed list and the leaf escalates. It does not choose.
- **An expected answer in the catalogue** that is marked as following from a ruling but was not shown to Leo, or as resting on a proposal. The answers were traced by hand. A leaf that believes one is wrong does not edit it: it disputes it, with the answer the catalogue gives, the answer it believes right, and the sentence of the specification each rests on.
- **This PRD's own mechanism** (sections 5.1 to 5.6: what a node is called, how the pass is computed, what the walk returns, how a search steps). It is a starting form. A leaf may build it differently, provided every entry and every scenario of section 10 passes with its expected answers unchanged and nothing in the contract or the specification is broken. It records what it built in section 5 in the same change. It does not escalate for this.
- **The contract.** A change beyond the wording of 5.13 is written on the leaf's branch and is not merged until Leo approves, as the core plan's section 6 says.

## 7. Decisions

Each is stated with what it costs. **Leo approved the plan on 2026-12-13.** D3, D4, D8, D10 and D11 are rulings he gave on questions of their own; the others he approved with the plan. **Amended on 2026-12-15:** D5 is withdrawn, D8 is overtaken, D13 point 5 is ruled, D7 is widened, and D14 to D20 are added; each new one says whether it is Leo's ruling of 2026-12-15, a decision he was told of and did not object to, or this plan's alone.

### D1. On what basis the consumer gate is passed

Section 4. *Recommended:* the basis Leo ruled for the core plan and the instance plan: the corpus is the consumer inside this PRD, and each leaf's signal is named entries passing in the merge gate. Added here: the sweep over the tracked sources, whose table a gate test holds. *Cost:* until the switch a user cannot run a design on the new kinds, and a fault that only a surface shows is found later. *Alternative:* a developer command that prints the new engine's answers for a file. The instance plan recommended it as the first thing the session-layer PRD builds, and it stays there.

### D2. Where things live

Section 5.1. *Recommended:* a new crate for the kinds and for choosing; the walk under a trial promoted to a public module of the instance crate; the pass in `reify-eval-source`; the stepped search in `reify-constraints`; the runner where it is, with a dev-dependency. *Why:* the instance kinds should not link a solver library, and which solver searches is a different thing to vary from what an instance is (the heuristics "well-defined purpose for each entity" and "carefully factored orthogonal dimensions of variability"). The walk is one deep function family with a narrow face (the heuristic "deep modules with appropriate nesting and coherent narrow interfaces"). *Cost:* the instance crate's public face grows by the walk, the types of `problem`, `Decision` and the reasons, and registration; the reasons are then enumerated in the instance crate, where today it enumerates none. *Alternative:* the kinds inside `reify-eval-instances`. Nothing is made public; the crate then depends on `reify-constraints` and on the system library it links, and holds two responsibilities.

### D3. Searches through trials first (ruled)

Leo, 2026-12-13: "Through trials first (Recommended)". Section 5.6. It changes the order of work under his pick of 2026-12-12 ("Propose, then accept") and nothing else: a trial still accepts every answer, and the real search still gains its own arithmetic. What it costs, as put to him: about 0.2 s for a first solve over ten formulas; the simplex loop and the objective forms written again; about fifty open tasks improving loops that only the old engine will call.

### D4. The existing solvers' loops are not hosted (ruled)

Part of the same ruling, whose words name the numeric and the discrete solvers. The discrete search is enumeration through trials; `CpSatSolver` and `mixed_solve` are not called. *Trigger for a faster discrete path:* the cost report of leaf σ showing discrete parts as a large share of solve work. *The pose solver is hosted* (leaf φ): it works on realized data, waits on no read, and proposes a pose that a trial accepts. Whether that stands is the geometry and compute design's.

### D5. A refused objective is the failure "not built yet"

**Withdrawn on 2026-12-15.** Leo's rulings on objectives give every case it refused a meaning, so nothing about objectives is refused: an objective that can choose nothing is a compile error of the second output (D14), and a rank that cannot compare is a reason on an unknown (D16). The text that stood:

Sections 5.7 and 5.8. *Recommended:* the solve answers the failure "not built yet", naming the objectives and task #11678; everything else in the design is worked out. It keeps the list of three failures Leo ruled on 2026-12-09. *Why not a compile error:* the instance plan's decision D5 keeps every tracked file compiling until the switch, and the objectives design will give these cases a meaning.

### D6. "Everything a solve is given" is read as the instance plan has it

Leo's ruling of 2026-12-08 says "Everything a sub's solve is given, arguments and the writer's names alike, is read before its first trial." The instance plan's section 5.6, item 6, which he approved on 2026-11-26, says a solve reads only the arguments its constraints read, and its scenario S10 pins it: `sub b : Plate { note = self.b.area / 40mm }` is no cycle when no constraint of `Plate` reads `note`. *Decided here:* the ruling is about when a thing is read, and item 6 about which things. If that is wrong, the `note` model becomes a cycle.

### D7. The documentation rule: the same exception

The project's rule is that a PRD which changes what a `.ri` author can observe carries the documentation chunks, a worked example, the cheatsheet's index line and a check that an author can find the feature. Leo granted the instance plan an exception (its decision D6) because until the switch the running tool does none of this. *Recommended:* the same here, with the obligation written onto task #10551 when this PRD is decomposed: the `solving` chunk, the meaning of "no value" and "not unique", a value just inside a strict bound, the report for a loop, the settings. Widened on 2026-12-15: claims by path, the order of objectives, the default, the reports, and the forms removed (`auto(free)` for a value, with what replaces it in the `parameters` and `solving` chunks; the margin; `cost_robustness_tradeoff`).

### D8. A container's objective above a child with its own unknown (ruled)

**Overtaken on 2026-12-15** by Leo's ruling "Claim by path" of 2026-12-13: nothing is inherited, a container decides a child's unknown only by claiming it, and the note is not built. On the model below, with `C`'s `k` written as a plain `auto` (as written, `auto(free)` is refused for a value), `w` is 1 mm and `k` is 5 mm by the default, with no note: `P`'s `minimize w` reads no unknown of `C` (entry `container-objective-does-not-reach-child-unknown`). The ruling that stood:

Leo, 2026-12-13: "The default, with a note (Recommended)", until the objectives design rules. Section 5.7 and specification 2.2. *As put:* the child takes its own terms or the default, and its decision carries a note. On `P { param w : Length = auto   constraint w >= 1mm   constraint w <= 9mm   minimize w   sub c : C {} }` with `C { param k : Length = auto(free)   constraint k >= 2mm   constraint k <= 8mm }`: `w` is 1 mm, and `k` is 5 mm with the note. *Not offered:* refusing the child's solve, which would change the 60 mm and 40 mm Leo was shown. *Alternative:* the same answer with no note, which leaves a container's written intent neither used nor reported.

### D9. How far a constraint is from holding is a node of its own

Section 5.6. *Recommended:* a measure node beside each constraint, and a cell for each term of an objective; the verdict stays a state. *Cost:* under a trial that reads both, a constraint's expression is evaluated twice, once for its state and once for its measure. *Alternative:* the measure inside the verdict, one evaluation. The core finds a stored result again by the content of what was read, so every reader of a verdict would then rest on the measure: the summary would run again whenever a measured value moved, and a solve's stored record would hold the measured values of constraints its unknowns cannot affect. It would also reverse the instance plan's "No measured value", which Leo approved.

### D10. A constraint that counts and fails blocks the solve (ruled)

Leo, 2026-12-13: "Blocked (Recommended)". Sections 5.5 and 5.8, specification 2.1. A constraint that counts for an unknown, or its guard, answers a failure, for a cause the unknown cannot affect: it reads a member whose kind is not built, say. On `S { param x : Length = auto   constraint x >= 3mm   constraint x <= 9mm   constraint x <= bore.diameter }` with `bore` a member that no kind evaluates: *Recommended:* the solve answers the failure "blocked", naming `bore`, and `x` has no answer. A failure is contagious everywhere else in the engine, and until the geometry kinds exist every tracked solve with a constraint over a shape is of this kind: the sweep lists each as blocked, with the task that owns what blocks it. *Alternative:* the constraint is left out and its fault reported, as Leo ruled for a constraint that cannot be evaluated: `x` is 6 mm. It gives more answers, each chosen while a constraint written on it could not be worked out at all.

### D11. Older solver tasks (ruled)

Leo, 2026-12-13: "As proposed (Recommended)". Section 11 has the table.

### D12. Priority

High, as the instance plan's leaves are: the capstone waits on this PRD's close.

### D13. Smaller choices made here: say if any is wrong

1. The gate for "nothing is silent, and blame is true" (task #10957) gets its edge onto leaf η, where every reason of the list fixed in 5.8 reaches the unknown and the summary, and not onto the leaf that first gives a reason.
2. One decision task covers loop solving, the two kinds of problem that answer "not built yet", and what becomes of the existing solvers and the open work on them. It waits on leaves ρ and τ, and not on the close leaf, which waits on the geometry and compute kinds: Leo was told the question of loops comes to him when the plan has landed.
3. This PRD's close leaf is a dependency of the capstone (#10552) and not of the session-layer milestone (#10551). Two leaves wait on the geometry and compute kinds, and the session-layer design should not wait for them.
4. Parts are split by absence only, judged before the first trial (specification 1, "Link"). A constraint that is left out still ties (specification Part 5, point 2).
5. An unknown that is the whole value of a child's parameter takes that definition's objective whether it is written `auto` in place or named by a `let` first (specification 2.2 and Part 5, point 13). Ruled: Leo, 2026-12-13 ("Like a constraint") and 2026-12-15 (the sixth smaller point, which adds an unknown passed inside an expression).
6. An unknown of a type for which no candidates can be derived answers "none found", a value with a reason, and not a failure: a tracked fixture tests `determined` on such an unknown today.
7. The tolerance of a decided real value is the kind's own, as specification Part 3 proposes it, and not a setting.
8. A constraint that calls `distance` or `parallel` over real-valued unknowns is an ordinary constraint over formulas and goes to the real search. No tracked source with an `auto` reaches the old engine's SolveSpace route today.
9. The language specification and the contract are amended in two steps (5.13): what restates a ruling now, what the specification still proposes after Leo has ruled it.

### D14. The new refusals and reports are the second output's, and no tracked source changes before the switch (told to Leo, 2026-12-15)

Sections 5.1 and 5.7. *Recommended:* the compile errors for `auto(free)` on a value, for `cost_robustness_tradeoff`, for a path that cannot be claimed, and for an objective that can choose nothing or reads no unknown, and the warning for one that reads an unknown decided below, are raised by the second output (`crates/reify-eval-source`) only, with codes "Origin: the second output". The old compiler and the old engine are not changed, apart from leaf ψ₂'s one coded error on a path of two or more hops, which is a parse error today. Every tracked source keeps compiling and meaning what it does until the switch (the instance plan's rule); leaf ψ₆ lists what changes then. Leo was told so on 2026-12-15 ("say if it is wrong") and did not object. *Cost:* until the switch the running tool accepts the forms the rulings removed, gives the answers the rulings replace (inheritance, the margin, the merged whole-model problem), and warns of nothing; each source to change waits in a list. *Alternative:* a refusal in the shared parser (`crates/reify-syntax/src/ts_parser.rs::lower_binding_value`, which every value `auto` passes and the type form does not): both engines see it at once, and about 37 tracked sources and 63 test files stop compiling or change before the switch, against the rule.

### D15. The reference finds the default's stretch by halving between listed values (told to Leo, 2026-12-15)

Section 5.6, step 1. *Recommended:* the reference tries each listed value and, between a listed value that fits and a neighbour that does not, halves on the fit verdict to the stated tolerance; it takes the midpoint and tries it once; a run of fitting values that reaches the first or last listed value answers "none found". Leo was told on 2026-12-15 that this widens "only tries listed candidates" of the option he picked on 2026-12-12, and did not object; gate θ₁ brings it to him (specification Part 5, point 19). *Cost:* about forty lines in leaf ζ; default rows of the reference compare within the stated tolerance, not exactly; an entry's list must bracket every stretch. *Alternative:* a reference with no default. Every nested model whose inner answer is a default then fails with it, and gate θ₁ shows nothing run about the default, so the default's first search has no predecessor to be checked against.

### D16. A conflict and an undetermined objective are reasons on an unknown, not failures (the meaning is Leo's ruling of 2026-12-15; the form is this plan's)

Sections 5.5 and 5.8. Leo ruled that where a rank cannot compare, the unknowns still open have no value, naming the objectives ("Only a real conflict", 2026-12-15). *Recommended:* that is the reason "objectives conflict" or "objective undetermined" on each such unknown, of class "other", so `check` fails; the solve's list of three failures stands. *Cost:* two more reasons in the closed list of 5.8. *Alternative:* a failure of the solve, which covers its whole group and would take the group's other parts with it, against Leo's ruling of 2026-12-10 that one failed part does not take the others.

### D17. Leaf ψ₂ takes the front half of the path form from task #8061 (ruled)

Leo, 2026-12-15: "A leaf of the solve plan, now (Recommended)". The option as put: "A new leaf builds the grammar, the editor's grammar and the syntax tree for a dotted path in braces now. It touches no held file. Until #8061, the old compiler answers "not supported yet" for such a path. Task #8061 keeps its old-engine half (resolution and geometry overrides), loses the grammar from its text and gains an edge onto the new leaf. Deep claims are then inside this plan and done before the switch." Task #8061 waits on #5436 and #6592, both held behind #10510, so as written it could not run before the switch (section 8).

### D18. What a path may name; a collection hop is "not accepted yet" (told to Leo, 2026-12-15)

Specification 2.8. *Recommended:* every hop is a single sub, and the last name is a parameter, whatever its default; a `let`, a value held in a `let` or a parameter, a port and a `priv` sub are not hops, and a `let` is not a last name, so a definition keeps a decision to itself with `let x : T = auto` and opens it with a `param`. A hop that is a list or keyed collection is a compile error "not accepted yet" that says to name the subs; whether a claim through a collection is one unknown per element or one value shared by all is written into the decision task of section 11. Leo was told both on 2026-12-15 and did not object. *Cost:* a claim cannot reach into a list or a value for now. *Alternative:* only a parameter whose default is `auto` may be claimed, which a depth-one claim of a parameter with a plain default already contradicts; or a `let` may be claimed, against the language's rule that a `let` cannot be set from outside.

### D19. Two assignments in one braces body: the language's rule, on the new engine too (this plan's)

Specification 2.8. Where two definitions write one parameter, Leo ruled that the outermost holds ("The outermost line holds", 2026-12-15). Two assignments to one name or path in one braces body are not that case. *Recommended:* no new rule: the language specification's 4.9 holds on the new engine as on the old compiler (a warning, and the first assignment wins), for a name and a path alike, plain or `auto`; leaf ψ₃ adds the warning to the second output. Today the instance layer takes the last of the two (`written_arguments.rs::WrittenArguments::for_parameter`) with no diagnostic. "The first wins" is for unguarded repeats: several assignments to one target of which any is guarded stay as built, where `for_parameter` answers `SeveralGuarded`, the unbuilt `SeveralGuardedArguments`. Not put to Leo. *Cost:* the answer depends on the order of two lines, beside Leo's lean that the language is declarative. *Alternative:* a compile error on the second output for any repeated assignment, which changes the rule of 4.9 for plain values at the switch.

### D20. The hint on a violated constraint (told to Leo, 2026-12-15)

Specification 2.8, the bullet on a constraint. A constraint that reads an unknown decided below only checks (ruled 2026-11-25). *Recommended:* when it is violated or undetermined, its report names each unknown it reads directly that is decided below, and the line that would claim it; a constraint that holds says nothing, and nothing is raised at compile time. Leo was told on 2026-12-15 and did not object. *Cost:* the hint is carried by the report, which leaf η builds; ψ₅ adds it. *Alternative:* a compile-time warning on every such constraint, which warns for ever on a check that is doing its job.

## 8. Preconditions, and what was verified

Verified at main `f973c930a7` on 2026-12-13 by reading code, by the grammar gate, and by reading task records. Nothing was built or run. Six seats did the reading (seam, solvers, census, tasks, documents, models), three critics checked the drafts' claims in the tree, and the lead checked the claims a decision rests on. Main was at `8891483d19` when the last critic read; nothing these claims rest on changed between the two commits.

| Assumed | Checked how |
|---|---|
| A solve kind can be supplied from outside `reify-eval-instances` | **not as built.** `MemberKinds.solves` is private; its one setter, `MemberKinds::with_test_solver`, is compiled only under `cfg(test)` or the feature `test-solver`; `Problem`, `Decision`, `Reason`, `Cause` and `core_seam` are `pub(crate)`; kinds are registered only in `host/core_calls.rs::OnCore`; the test solver's walk (`test_solver/trial.rs`, `solve.rs`) imports about fifteen items the crate does not export. Leaf β builds the seam |
| `problem` relates an unknown to the constraints it can affect | **not as built.** It carries one union of outside reads (`problem_node.rs::outside`). The per-constraint reads exist in the second output (`TableReads::constraints`, `TableReads::written`) to the first step of a path and are read only by `constrained.rs` and `summary.rs`. `can_read.rs` is 961 lines. Leaves γ₁ and γ₂ build the relation |
| How far a constraint is from holding reaches a solve | **not as built.** `problem.rs::ProblemConstraint` is a step, guards and a shape; a verdict is a state (`verdict.rs`, "No measured value"), and its content is the whole verdict. Leaf ε₁ adds a node beside it |
| An objective, or one term of it, can be evaluated | **not as built.** `problem.rs::ProblemObjective` is a sense, a unit's key and guards; no kind evaluates one, and the code that evaluates a unit (`adapter/drive.rs`, `adapter/rounds.rs`) is `pub(crate)`. Leaf ε₁ adds a cell for each term |
| `problem` says whether an `auto` is written `auto(free)` | **no.** `written_auto.rs::is_auto` matches any `auto`; `ProblemUnknown` is a place, guards and a guard it is given under. Leaf γ₁ |
| The walk under a trial gives every counting verdict with where its gap starts | **not as built.** `test_solver/trial.rs::Walk::holds` answers one boolean, judges by the core's "depended" flag, and finds a made instance only through a verdict's refs or a constructor `auto`; `cause.rs::Cause::Read` is one hop. Leaves β and γ₂ |
| A body can open views one after another and read through them | read: `Cx::suppose`, `View::read` returning the outcome and whether it depended; a view inside a view is built (#10563 is done) |
| A body may read plainly after it has opened a view | **no.** `executor.rs::advance` refuses a read once the task has opened a view (`Failure::ReadOutsideView`); a section is still allowed. So everything given is read before the first view, which is what Leo ruled |
| The core's "cycle" says which places are on the ring | **no.** `failure.rs::Failure::Cycle` is a unit variant; `cycle.rs::Broken` keeps the ring inside the core. The report node of 5.8 |
| A setting can reach a body | read: a snapshot input read before the view, as the test solver's candidates are (`Host::load_solving`) |
| A body can be cancelled | read: `Cx::cancelled`, `Section::cancelled` |
| A body can report progress outside a section | **not built.** Only `Section::progress` exists. Core task #10574 is pending and waits on #10572, which is blocked. Leaf π₂ waits on it |
| A section has a resource to run on | **not registered.** `Cx::exclusive` runs on the thread of a resource the host adds (`host.rs::add_resource`); the instance crate's host adds none. Leaf β adds registration; leaf ο registers one |
| A body can start from last time's answer | **not built** (`Cx::previous`). Not used |
| A nested solve is found again after an unrelated edit | **no.** A view-opener whose trials opened an inner view is filed nowhere (contract section 6). Core task #10894. Leaf σ measures it |
| `reify-constraints` can be used without the old engine | read: it depends on `reify-core`, `reify-ir`, `reify-expr`, `reify-stdlib` and on no evaluation crate; no file of it is on the hold list. Its build needs the system `slvs` library |
| The numeric solver's loop can be driven by a body that waits on reads | **no.** `solver/core.rs::solve_core` hands the loop to `argmin`, whose cost function is synchronous |
| The solver pieces for bounds and residuals can be called from another crate | **no, and they take a flat problem.** `mod solver`, `mod inequality` and `mod domain` are private; `solver/residual.rs::comparison_violation` is a private function; `solver/derive.rs::derive_domains` is `pub(crate)` and takes `ProblemParts`. Only `hc4`, `interval`, `relate_solve`, `trust_region`, `scaling`, `linalg` and `sketch` are public modules. Leaf κ₁ makes the pieces public |
| A flat problem can be built from an instance's units | read, **not built**: a unit's references are numbered within the unit (`reference_table.rs::Reference`) and resolved to places by the instance crate's private `adapter/reader.rs`; `CompiledExpr::map_value_refs` renumbers. Leaf κ₁ builds it in the instance crate |
| A view can suppose an undefined cell | read: `substitution.rs` holds an outcome, and an undefined cell is a value; the instance crate's one constructor supposes defined values only. Leaf β |
| A node that reads a solve on a ring is off the ring | read: `cycle.rs::broken`; `core_seam.rs::optional` against `::optional_sharing_cycle`; contract 7.7. A second critic checked it |
| The numeric solver returns the centre under an objective | read: task #10497, measured 2026-11-24; the header of `crates/reify-constraints/tests/objective_seed_parking_triage.rs` gives the 5e-7 that causes it |
| The runner can compare a search's real value | **not as built.** `tests/corpus_runner/value_match.rs` accepts a value within 1e-9 relative. Leaf α adds the form for a value within a search's stated tolerance |
| A count that is an unknown reaches the collection | read: `param n : Int = auto` with `constraint xs.count == n`; the count cell reads `n`, and a trial sees its elements (entry `collections/solved-count-creates-elements-after-solve`) |
| A connector's `auto` and a single sub's `at auto` are listed as unknowns | read: `argument_unknowns.rs::of_member` |
| An `auto` the instance layer cannot place makes `problem` refuse whole | read: an unanchored constructor `auto`, a member at or below an else branch (#10648, pending), a port body's constraint (#11763, pending). The solve of such an instance is blocked, which is the ruled answer for a failed thing read before the first trial |
| The corpus | counted: 222 entries; 45 list candidates; 11 need `solve-real`; `waiting.toml` has 26 waiting, 11 of them on #10610; the disputed list is empty |
| Every source in the catalogue parses | grammar gate: every fixture exits 0; the count is in the catalogue's header |
| A dev-dependency cycle passes the crate-strata check | read: `scripts/assert-crate-strata.py`, `SKIPPED_DEP_KINDS = frozenset({"dev"})` |
| The contract and the language specification are read by compiled checks | read: `crates/reify-eval-core/src/lib.rs` and its tests; `scripts/spec-anchor-lint.sh`, `crates/reify-syntax/src/keywords.rs`. So leaves χ₁ and χ₂ go through the merge queue |
| Every "Now" text of 5.13 | string search in the two documents |
| The counts of section 5.12 | recounted with the scripts of 2026-12-08 over `git ls-files '*.ri'`; the strict-bound row from a comment-stripped scan by a critic |

Activation: on Leo's approval. Leaves α and χ₁ wait for nothing.

**Verified for the amendment, at main `54147859b3` on 2026-12-15.** By reading code, documents and task records; not run. Each row names the seat that read it (section 18).

| Assumed | Checked how |
|---|---|
| The name of an assignment in a sub's braces is one identifier everywhere | read by seat path-form-reader: `tree-sitter-reify/grammar.js::param_assignment` and `::named_argument` take one identifier; the syntax tree's `SubDecl::spec_param_overrides` is `Vec<(String, Expr)>`; `reify_core::PathName::new` (`instance_path.rs`) rejects a dot. Leaf ψ₂ widens the first three (never `named_argument`) and ψ₃ the second output's names |
| How a depth-one `auto` argument is built today | read by seat path-form-reader: `unit.rs::instance_arguments` marks it unknown; `argument_unknowns.rs::of_member` lists it at the writer's site `/auto[p.t]`, anchored by `AutoAnchor::Member`, which holds one sub name; `problem_node.rs::named_unknown` drops the leaf's own `auto` when an argument is given. A path needs a path anchor and a hand-off through the instance in between (ψ₃, ψ₄) |
| Instances given different arguments differ in content | read by seat path-form-reader: `WrittenArguments`'s `Hash` covers its writer, the arguments, and the member it is written for only where an argument is `auto`. Inferred, not built, for a path (scenario P1) |
| Two assignments to one name in one braces body | read by seat path-form-reader: the old compiler warns and the first wins (`entity.rs::compile_entity`, pinned by `spec_param_override_compile_tests.rs::non_auto_override_duplicate_in_body_warns_first_wins`); on the new engine `written_arguments.rs::WrittenArguments::for_parameter` takes the last, with no diagnostic (decision D19) |
| The second output reports only its own diagnostics, and none is a warning | read by seats path-form-reader and removal-code: the header of `crates/reify-eval-source/src/lib.rs` says the old compile runs "as the resolver" and its diagnostics are not forwarded; no `Severity::Warning` in `crates/reify-eval-source/src`. Leaf ψ₃ adds the channel |
| The corpus runner pins a compile error by code, and cannot pin a warning | read by seat path-form-reader: `tests/corpus_runner/compile_step.rs::compile_problems_at` keeps errors only; `expectation.rs` has no warning row. Leaf α₂ adds one |
| Where the new refusals fit | read by seat removal-code: `auto_placement.rs::rejections` walks every member's expressions with `written_auto::is_auto` and reads the syntax tree, where `ExprKind::Auto { free, .. }` is visible; `written_auto.rs::is_auto` drops `free`, and `problem.rs::ProblemUnknown` carries none |
| A value `auto(free)` and a type argument take different paths | read by seat removal-code: every value site lowers through `ts_parser.rs::lower_binding_value`; the type form through `lower_type_args_from_node`; the grammar's `auto_keyword` is shared by both and by `at`, so it is not touched |
| `cost_robustness_tradeoff` is a name, not syntax | read by seat removal-code: it is recognised only in the old compiler, in the `MemberDecl::Minimize` arm of `entity.rs`; nothing in the second output or the instance crate knows it |
| The old engine's `free` warning and the merged whole-model problem are in held files | read by seats removal-code and removal-sources: the warning is emitted from `engine_eval.rs` and `engine_edit.rs`, the merge from `engine_eval.rs` and `resolve_order.rs`, inheritance from `scope_containment.rs`; all on the hold list. The non-held old compiler passes `inert_objective.rs::objective_inheritance_possible` and `one_sided_auto.rs::template_is_judgeable` read inheritance too, and stay as they are |
| Task #8061 cannot run before the switch as written | read by seat path-form-reader: its files are `tree-sitter-reify/grammar.js`, `gui/src/editor/reify.grammar` with its grammar test, `crates/reify-ast/src/decl.rs`, `crates/reify-syntax/src/ts_parser.rs`, `crates/reify-compiler/src/entity.rs` and `scripts/verify.sh`, none in the second output or the instance crate; its open prerequisites #5436 and #6592 both wait on #10510 |
| The fixture that holds the STEP plan's surface stays unparsable | read by seat path-form-reader: `tests/prd-gate/fixtures/step_import_surface.ri` is pinned `MustErrorKind::CstFault` in `tracked_ri_parse_guard.rs::MUST_ERROR_RI_FIXTURES`; it uses other new grammar too, so leaf ψ₂ leaves the pin |
| What of the solve plan had landed | read by seat task-sweep: α (#11834) and χ₁ (#11861) are done; every other leaf is pending, and only β (#11835) has a plan; ζ, μ and ν wait on #11678 by an edge; ν's dependents are ξ and ω |
| No anchor in the language specification's sections χ₃ edits | read by seats removal-code and prd-amender: no `sc-anchor` line in 2.9, 8.7, 9.3 or 10.4 to 10.8; `scripts/spec-anchor-lint.sh` reads anchors only |
| Every "Now" text of the χ₃ block of 5.13 | string search by seat prd-amender in the three documents |
| The counts of 5.12's amended rows | counted by seat removal-sources over `git ls-files '*.ri'`, by the rules each row states; the tied-unknown row from the objectives sitting's census, not counted again |
| Two branches touch the contract | read by seat path-form-reader: `task/10573` and `task/10574` add amendment-log rows and are not merged; neither touches section 8 |

## 9. Seams with other work

| Neighbour | Direction | What crosses the seam | Owner | State |
|---|---|---|---|---|
| The instance plan (`docs/prds/instances-on-the-core.md`) | consumes, and widens | `problem`; `Decision` and the reasons; the kind of `solves` and its bindings; the unknown's cell; the verdict and its measure; the walk under a trial; the summary; the corpus and its runner | The instance crate owns the types, the walk and the flat problem. This PRD's leaves α, β, γ₁, γ₂, ε₁, δ (the summary reads the planning node), ε₃, η and κ₁ edit that crate, and record what changed in that plan's section 5.6. Its leaf θ₂ (#10648, in progress) edits the same crate: a leaf of this PRD rebases on it | its 5.6 is built |
| The core (`docs/prds/evaluation-core.md`) | consumes | views, a view inside a view, sections and resources, cancelling, snapshot inputs | the core plan. This PRD changes nothing in `reify-eval-core` | built, but `Cx::progress` (#10574) |
| The objectives design (task #11678) | consumes | Leo's rulings of 2026-12-13 to 2026-12-15 | this PRD builds them (section 5.7) | ruled; this amendment |
| The STEP assembly import plan (`docs/prds/v0_6/step-assembly-import.md`, task #8061) | shares the path form | a dotted path as the name of an assignment in a sub's braces | since 2026-12-15 this PRD owns the front half: the grammar, the GUI's grammar mirror and the syntax tree (leaf ψ₂, decision D17). #8061 keeps the old compiler's resolution of a path and the geometry overrides, gains an edge onto ψ₂, and carries a note of the rulings that bear on a path (the outermost holds; a guarded hop is checked when evaluated) | #8061 pending, held through #5436 and #6592 |
| Braces on a list sub (no task owns them; the language specification's 8.7 and the instance plan's section 12.5 name task #5482, the indexed-sub leaf, as when they may arrive, and that task builds none) | none | nothing: a claim through a collection is "not accepted yet" (decision D18), and what it would mean is the decision task's question (section 11) | Leo, at that decision task | not designed |
| The instance plan, for the amendment | widens | the path argument and the claimed unknown in the instance crate; its 5.6 item 4 is withdrawn and its 5.7 row on objectives in braces restated (5.13, χ₃) | leaves ψ₃ and ψ₄ edit the instance crate and record it in that plan's 5.6 | built |
| The session layer, for the amendment (task #10551) | produces for | leaf ψ₆'s dated list of the tracked sources the rulings change; the documentation of decision D7 as widened | #10551 changes the sources at the switch and owns the documentation; the type-argument form of `auto(free)` is unchanged | not authored |
| The old objective programs (`docs/prds/v0_6/objective-scope-inheritance.md`, `docs/prds/v0_6/whole-model-objective-coupling.md`, `docs/prds/v0_6/continuous-cost-minimisation.md`) | leaves beside | nothing: they describe the old engine's inheritance, merged whole-model problem, margin and tradeoff form, which the new engine does not build | at the switch, the tests that assert those (inheritance, the merged problem, the margin, the tradeoff form) go with the old engine, and the sources they read change or go as leaf ψ₆'s list says | landed on the old engine |
| The geometry and compute design (task #10611) | waits on | a measured shape or an FEA result under a trial; a realized shape for a pose; declared tolerances on results that are not deterministic | #10611 owns the kinds and the tolerances. This PRD owns leaves υ and φ. #10611's decomposition adds the edges from them onto its leaves (a note on #10611, section 11) | not designed |
| Core task #10894 (keep a nested solve across edits) | measures for | leaf σ's report | the core plan | made pending behind σ |
| Core task #10572 (what was there last time) | none yet | a search started from last time's answer may return another acceptable value and never another class (specification Part 3) | the core plan | blocked |
| The session layer (task #10551) | produces for | decisions and reasons; the report for a loop; settings; progress events; the sweep's table and its list of sources that change | this PRD owns each as data. The session PRD owns every surface, the wording of a report, where a setting is written, the second hop of progress, more than one thread for solver arithmetic, the documentation (decision D7), and deleting the entry points of `reify-constraints` that only the old engine calls | not authored |
| The verification gates (#10955, #10957) | produces for | the integration leaf ρ; the reasons at leaf η | the gates | pending behind #10610 |
| The verification gates added on 2026-12-13 (#11880, #11881; section 11) | produces for | the pass of leaves γ₁ and γ₂; the reference solver of leaves ε₂, ε₃, ζ and η | the gates | pending behind those leaves; gate θ₁ waits on #11881 |
| The verification gate for the flat problem (#12000; section 11.1) | produces for | the flat problem of leaf κ₁ | the gate's pre-authorised session | pending behind leaf κ₁ and dark-factory task 14038; leaf λ waits on it |
| The old solver programs (`docs/prds/v0_6/geometry-algebra-solver-unification.md`, `docs/prds/v0_6/solution-set-completeness.md`) and the open tasks on `solver.rs` and `cpsat.rs` | leaves beside | nothing. They improve loops the new engine does not call. A stronger core from either could later be a search behind the interface of 5.6 | Leo, at the decision task of section 11 | active |
| The constrained-sketch plan (`docs/prds/v0_6/constrained-2d-sketch.md`) | none | it is building a lowering from `.ri` to `solve_sketch`; a sketch's unknowns are not this PRD's | that plan; the geometry and compute design for where a sketch's solve sits on the new engine | active |
| The old engine, `crates/reify-eval` | none | nothing | | |

## 10. Boundary scenarios

What the neighbours rely on, written from their side. Each is a test named `scenario_<id>`, written by the leaf in its last column.

**Facing the instance layer.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| I1 | No solve kinds registered | a host built without the solve crate | an unknown is blocked by `no-kind-supplied`, as the instance plan's S7 | β |
| I2 | An instance with no unknown and no objective costs nothing | 100 identical subs with no `auto` | no planning node and no solve runs; `tests/instance_cost` unchanged | δ |
| I3 | A sub and a value answer alike | every entry that has both forms | equal decisions and equal reasons | ε₂ |
| I4 | A reason is never dropped | an unknown that no member reads, with no value that fits | its cell and its instance's summary carry the reason | η |
| I5 | A purpose never counts | the instance plan's S4, with the real kinds | the unknown is decided as without the purpose | ε₂ |
| I6 | The public walk serves the test solver | every entry the test solver ran, with the test solver built on the public walk | the same answers | β |
| I7 | A measure agrees with its verdict | every constraint of the corpus that has a measure | the state the measure implies is the verdict's state; a constraint that is no combination of comparisons has none; no reader of a verdict runs again when only a measured value moves | ε₁ |
| I8 | A term's cell is the objective's term | `let total = rail + post` with `minimize total`, and `minimize rail + post` | the same term cells with the same values; a term has a value where its sum has none | ε₁ |
| I9 | An inner instance answers as it would given literals | each nested entry, and the same inner instance given the outer trial's values as literals | equal decisions | ε₂ |

**Facing the core.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| K1 | Only the places that take its answer are supposed | every solve of the corpus | each place a view supposes is an unknown's cell of that solve's group | ε₂ |
| K2 | The order of requests does not matter | every entry, asked in both orders, and on a fresh core | equal answers | ε₂ onward, by the runner |
| K3 | A loop is reported from both sides | the entry `loop-between-solves-is-cycle` | each report node names both solves and the reads that close the loop, the same whichever is asked first | η |
| K4 | A solve's result is found again | an entry with an edit that the solve does not read | no body run of the solve, where it has no solve nested in it | ε₂ |
| K5 | A cancelled solve stores nothing | a request ended during a long search | no result at the solve's path; the body stops within one step | π₁ |
| K6 | The claim of determinism holds | the core's debug re-run over the corpus | no claim reported false | ε₂ onward |
| K7 | The last trial is the final state | every solve entry | the final state runs no body that the last trial ran | ε₂, and kept by η |
| K8 | A ring keeps its answers | the two entries that pin a ring between solves, with the reference | "cycle" at each place, whichever is asked first | ε₂ |

**Facing a solver.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| V1 | A proposal a trial turns down is not the answer | a search stubbed to propose a point outside a bound | the decision is not that point | ε₂ |
| V2 | A search does not start from a current value | one problem solved on two cores whose earlier requests differ | equal answers | λ |
| V3 | "No value fits" is never a guess | a feasible problem on which the search is stopped by a setting of 1 step | "none found" naming the setting | λ |
| V4 | The two evaluators agree | every part the flat problem covers whole, in the corpus and the sweep, searched through trials and by the solver's own arithmetic | the same decisions | ο |
| V5 | A limit is a setting | each setting of 5.10 lowered on an entry | the answer changes to "none found" naming it, and back when it is raised | ι, and each search |
| V6 | The flat problem is the instance's problem | every plain part of the corpus | each constraint of the flat problem, evaluated at a point by the solver's arithmetic, gives the measure the engine gives under a trial of that point | κ₁ |

**Facing a host.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| H1 | An unknown's decision is read by path | any solve entry | decided with its value and what it carries, or the reason and what it carries | η |
| H2 | A kind of problem not built is loud | each kind of 5.12 that answers "not built yet", several tied unknowns (naming μ₂) among them. Since 2026-12-15 no objective is refused, so H2 covers no refusal | a failure at a solve that names the kind and its owning task or leaf; the rest of the design is answered; the summary counts it | δ |
| H3 | Progress reaches a request | a long search | events at the solve's path, for every live request that needs it | π₂ |

**Facing the objectives rulings** (added 2026-12-15).

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| R1 | Ranks do not depend on the order of requests | the entry `two-parts-of-opposite-sense-in-one-rank`, asked in both orders | the result's ranks list both writers at one rank, after the owner's, in both orders (`scenario_r1_ranks`) | ζ |
| P1 | A path argument is part of what an instance is given | a `Mid` given `leaf.t` by path beside one given nothing, and two `Mid`s given the same path argument | the first two do not share a result; the two identical ones do, and the core's counters show one body run between them | ψ₃ |
| P2 | A claimed unknown is listed by its claimer only | the entries `claim-by-path-lets-a-container-decide-at-any-depth` and `two-definitions-write-one-parameter-the-outermost-holds` | the claimer's `problem` lists the unknown; the leaf's `problem` lists none for that parameter, and no `problem` lists an unknown that an outer claim took | ψ₄ |
| S1 | The second output's refusals leave the old compile alone | every tracked `.ri` source | the old compile's diagnostics and `reify check`'s exit code are those of main before ψ₁ | ψ₁ |
| S2 | A compile error names only lines that compile | each root of `objective-that-can-choose-nothing-is-a-compile-error` whose message names claim lines, with those lines written in | the source compiles with no such error for the unknowns named | ψ₅ |
| D1 | The default's stretch search starts from no current value | the `Slot` of `default-is-the-middle-of-the-widest-stretch-that-fits`, solved on two cores whose earlier requests differ | equal answers and equal trials, with scenario V2 | μ |

The tests of these six scenarios are named so as to collide with no test on main, where `scenario_s1` and `scenario_s2` already name the instance plan's: `scenario_r1_ranks` (ζ), `scenario_p1_path_sharing` (ψ₃), `scenario_p2_claimed_leaf_problem` (ψ₄), `scenario_s1_refusals_leave_old_compile` (ψ₁), `scenario_s2_message_lines_compile` (ψ₅) and `scenario_d1_stretch_no_start` (μ).

## 11. Tasks, holds and priority

- **No hold applies.** No task of this PRD depends on the old-core holder (#10510), directly or through another task.
- **Edges added when this PRD is decomposed:**
  - the close leaf ω as a dependency of the capstone, task #10552;
  - task #10955 (each `auto` is one decision) onto leaf ρ, and task #10957 (nothing is silent) onto leaf η. If either gate has already escalated, the edge is added and its escalation resumed, as the note of 2026-12-02 on task #10610 says;
  - core task #10894 onto leaf σ, and it is made pending, so that it reaches Leo with the measurement;
  - leaf π₂ onto core task #10574.
- **Tasks filed outside the leaves, each waiting by an edge and pending:**
  - a decision task, #11864, "the next steps of solving power": loop solving; an unknown inside structure that another unknown of the same solve controls; pose and real unknowns in one part; and what becomes of the existing solvers' loops, of the two old solver programs and of the open tasks on `solver.rs` and `cpsat.rs` (38 and 22 on 2026-12-13, about fifty in all). It waits on leaves ρ and τ. Every failure "not built yet" for the two kinds names this task;
  - a decision task, #11865, for "a way for a solve kind to say that it meets the tighter rule of determinism" (note L of task #10610, item b), waiting on leaves υ and φ;
  - two verification gates, filed on 2026-12-13 after the decomposition, on Leo's word ("File both"). Each escalates to him when it dispatches and offers a session that runs the `create-formal-verification-skill` skill. Task #11881 is a first pass, on the reference solver alone, of the statement "each `auto` is one decision, made where it is written, by exactly the constraints that bear", whose own gate (#10955) waits on leaf ρ and is then the second pass, on the searches. It waits on leaves ε₃, ζ and η, and gate θ₁ waits on it, so that Leo has the check beside the text he rules; no build leaf waits on θ₁. Task #11880 checks the pass of 5.3 against trials: that it lists every constraint an unknown can affect, and gives the same relation however the design is written. No pass of #10955 can see a fault in that relation, because the solver and its judge share it. It waits on leaves γ₂ and ε₂, and nothing waits on it;
  - a third verification gate, task #12000, filed on 2026-12-14 on Leo's word, for the flat problem of leaf κ₁. It differs from the two above: its session is pre-authorised, so the escalation watcher spawns it as soon as κ₁ lands, with no ask, and leaf λ waits on it. Section 11.1 holds his ruling and the wiring.
- **Notes onto other tasks, at decomposition and with Leo's approval:** onto task #10551, what section 9 gives it and the obligation of decision D7; onto task #10611, that its decomposition adds edges from leaves υ and φ onto the leaves that build what each needs, and that declared tolerances are a requirement on them; onto task #11678, section 5.7's table and the list at the end of the specification's Part 5.
- **Older solver tasks.** Leo's note of 2026-12-02 asks that #6679 be re-pointed or cancelled when this design is decomposed, with #6677 and #6680 considered. Under his ruling of 2026-12-13 the new engine does not call the loop those tasks change, so nothing here needs cancelling. He approved this table on 2026-12-13 ("As proposed"):

| Task | What it is | Proposed |
|---|---|---|
| #6679 (held behind #10510 since 2026-12-02) | the old program's leaf on derivative-based solves through kinks, with a warning beside a solved value | re-point it onto the decision task: it stays held, gains an edge onto that task, and its text says that on the new engine its warning would be a diagnostic of a solve's result and its derivatives a way to propose. That puts off the choice between re-pointing it to work and cancelling it until Leo decides what becomes of the old program |
| #6677 | the old program's integration leaf: one problem for poses and real unknowns. What it changes is in two held files of the old engine (`engine_build.rs`, `engine_eval.rs`), and it has no hold edge | a hold question for Leo, with the recommendation to hold it behind #10510: the hold note judges a task by what it changes. Holding it also holds what waits on it: #6678, and through it #6680; #6681, #6683, #6687, #6713, #6903, #9134 |
| #6678 | the old program's leaf that retires the penalty weight, the cause of the 14 mm | leave. It waits on #6677. The stepped search does not have the fault |
| #6680 | the old program's leaf on a reduced-gradient objective loop | leave. It waits on #6678 |
| #6572 (held behind #10510, and behind the follow-up holder #10376) | a guarded constraint never reaches the old solver; a nested else-arm over-activates | it stays held. Its first case is carried by an existing corpus entry (`unknowns/guarded-auto-and-constraint-bear-when-present`); its second can run after #10648 |
| #7632, #7643 (both behind the follow-up holder #10376) | two defects of the old floored solve: it answers "infeasible" for a region that is feasible, and searches for a point it then discards | leave both. #7632's measured case was a catalogue entry for leaf ν. Amended 2026-12-15: with the margin removed, both lose their subject at the switch, when the floored solve goes with the old engine; the entry stays as #7632's regression, `money-objective-on-a-feasible-region-is-decided-just-inside`, decided just inside the bound |
| #6554 | the discrete solver does not demote a strict `auto` that is not unique | leave. It is an interim fix for the old engine, blocked at its merge since 2026-12-13. On the new engine leaf κ₂ gives the ruled answer |

- **Priority:** decision D12.
- **Added on 2026-12-15, by the amendment** (section 18):
  - **Leaf ν (#11850) is cancelled** by Leo's ruling "Remove both". Its two dependents keep and lose the edge: ξ (#11851) and ω (#11863).
  - **Edges added:** ω onto α₂, μ₂, ψ₁ to ψ₆ and χ₃ (it stays an edge of the capstone #10552, and counts ν as cancelled); ζ onto α₂; μ onto α₂; ρ onto μ₂, ψ₅ and ψ₆; θ₁ onto ψ₅; θ₂ onto μ₂; task #8061 onto ψ₂; the decision task below onto ψ₄.
  - **A task filed outside the leaves:** a decision task, "the claims the path form does not reach" (#12090). A gate that escalates to Leo when it dispatches, with two questions. First, a claim in a call's arguments, `Mid(leaf.t: auto)`: the models and the three options of 2026-12-15, of which he picked "Later, with a task". Second, a claim through a collection, on this model: `structure def Rib { param t : Length = auto   constraint t >= 2mm   constraint t <= 10mm   pub let mass = t * 2 }`, `structure def Deck { sub ribs : List<Rib>   constraint ribs.count == 3 }`, `structure def TopR { sub d : Deck { ribs.t = auto }   constraint self.d.ribs[0].t >= 8mm   minimize self.d.ribs[0].mass + self.d.ribs[1].mass + self.d.ribs[2].mass }`. One unknown per element gives 8, 2 and 2 mm; one value shared by all gives 8, 8 and 8 mm. And which design gives a list sub its braces. It waits on ψ₄, and nothing waits on it.
  - **Notes:** onto task #8061, that it is narrowed to the old compiler's resolution and the geometry overrides, and the rulings of 2026-12-15 that bear on a path (the outermost holds; a guarded hop is checked when evaluated); onto task #11860 (φ), that `at auto(free)` stays and γ₁ carries its mark; onto task #10551, leaf ψ₆'s list, decision D7 as widened, and that the type-argument form of `auto(free)` is unchanged; onto the verification gates #11880 and #11881, that the relation now follows a claim by path and that the reference compares rank by rank.
  - **Older tasks the rulings touch.** #7632 and #7643 lose their subject at the switch (the table above). #10497 (the old solver answers the centre under `minimize`) and #8026 (a tied CP-SAT optimum is silent) are unchanged: both are old-engine defects, and on the new engine a written objective chooses and a tie is "not unique". #11989 (a nit on the runner's `cost_margin` setting) loses its subject when leaf α₂ removes the setting. #6737 (an opt-in to the margin for objectives that are not `Money`), #5835 and #7064 (the old merged whole-model solve) are old-engine work the rulings make moot on the new engine; each is the switch's to settle.

### 11.1 Ruling of 2026-12-14 on the verification gate for the flat problem

Leo, in the plan session on 2026-12-14, verbatim:

> add a gate for the flat problem, and pre-authorize the watcher to immediately (As soon as the gate fires, even if in AFK mode) /spawn (fable, x-high) /team that gate task

The gate is task #12000: formal verification of "the flat problem is the instance's problem, and its bounds cut off no candidate that fits" (leaf κ₁, section 5.6). The ruling pre-authorises one spawned session: a `/team` session that takes task #12000, launched as soon as the gate's escalation fires, whether Leo is at the keyboard or away, with the model `fable` at the effort `xhigh`. His words give `/team` no `--fable`, so they set the session's own model and do not pre-authorise fable seats.

What he answered. Asked on 2026-12-13 where the `create-formal-verification-skill` skill would fit, the plan session named the flat problem as a third place and filed nothing for it. Asked what that meant, it described the flat problem and put the option: "I would file a third gate that waits on #11846, with #11848 waiting on it so the check runs before the real search relies on it. That edge would put your go-ahead on the build path, which neither of the two filed gates does."

How it is wired:

- Task #12000 is a pure gate (`task_kind=deterministic`, `always_escalates=true`, no `before_done`) that waits on leaf κ₁ (#11846). When κ₁ is done it files an escalation.
- It carries `metadata.x_preauthorised_spawn`, whose `ruling_ref` names this section and whose `model` and `effort` hold the launch spec. The escalation watcher spawns the brief in the task's description with no further ask (dark-factory `skills/escalation-watcher/SKILL.md`, "Pre-authorised gate spawn").
- When this was written, that skill's spawn step passed neither a model nor an effort. Dark-factory task 14038 teaches it to pass the key's two fields, and the gate waits on that task as well, so that it cannot fire before the watcher can honour the launch spec.
- Leaf λ (#11848) waits on the gate. The spawned session resumes the gate when the check and its project skill are on main and the check passes. If the check finds a fault in the flat problem, the session leaves the gate pending, so that λ does not build on the fault before Leo has seen it.
- Leaf κ₂ (#11847) also reads the flat problem's bounds and does not wait on the gate: the option put to Leo named λ only, and the runner compares κ₂ with the reference on every entry that lists candidates.

## 12. Decomposition plan

Thirty leaves at decomposition. The amendment of 2026-12-15 added nine (α₂, μ₂, ψ₁ to ψ₆, χ₃), rewrote two (ζ, μ) and cancelled one (ν), so thirty-eight are live. Each leaf's task id follows its label; the leaves added on 2026-12-15 are #12081 to #12089, and the decision task filed with them is #12090 (section 11).

### 12.1 Rules that hold for every leaf

1. **The corpus is the acceptance.** A leaf's signal is that the entries which need its word, and no word of a leaf that is not built, run and pass, in both orders of request, with the reference and, where the entry needs a search, with the searches. It adds its word to the runner's list in the same change.
2. **Never an approximation.** A kind of problem that is not built answers the failure "not built yet" with its owner. A search that cannot show an answer says "none found". Nothing is simplified, defaulted or taken from a current value.
3. **Section 6 applies.** A leaf never edits an expected answer or a ruling. A disputed entry goes on the list.
4. **The old engine's answers do not change.** No file on the held list is edited. A change inside `reify-constraints` adds, or makes public; it does not change what an entry point the old engine calls computes. The workspace's tests pass with no expectation edited. One exception, added on 2026-12-15: leaf ψ₂'s coded error in the old compiler for a path of two or more hops in a sub's braces, a form that is a parse error today (decision D17).
5. **Only a trial accepts.** No decision is given for a candidate that the acceptance module has not tried, and that module is the only code that judges a trial.
6. **No limit is a constant.** A count that ends a search or a range that changes an answer is read from the settings table of leaf ι. Until that leaf lands, the reference tries every combination of what an entry lists, with no limit.
7. **A new concept is a new file.** Every failure, note and warning has a code. A leaf's file list names files and never a directory. Leaf ε₂ lays the solve's body out as separate files for what is read before the first trial, the parts, the acceptance, the comparison of candidates, the answers and the report, so that a later leaf fills its own file.
8. **No test asserts a wall-clock bound.** Cost is asserted on the core's counters. Leaves ρ and σ each commit the counter totals of their gate run, and a later leaf that raises one says so.
9. **Every construction of what a body returns, and every call of the core, is in the new crate's own `core_seam`**, as the instance plan's rule 8 has it for that crate.
10. **A new test that stays on the merge gate is registered in the same change** with the guards that watch for one (`tests/infra/run-all-classification.manifest`, `.config/nextest.toml`), and a leaf runs `python3 scripts/assert-module-scc.py check` before asking for a merge.
11. **Tests are lean.** The catalogue is the test of behaviour. A leaf adds a test of its own only for what an entry cannot express: a property over generated inputs, a scenario of section 10, or a seeded failure of the runner.

### 12.2 The leaves

**Phase 0. The models and the seam.**

- **α (#11834). The catalogue becomes files, and the runner learns this PRD's forms.** Section 5.11.
  *Signal:* the validity test prints every new entry as waiting, with the leaf that owns its word; no entry waits on #10610; an expectation with a decision the loader does not know is refused by name.
  *Prereqs:* none.

- **α₂ (#12081). The amended catalogue becomes files, and the runner's vocabulary follows.** Added 2026-12-15. Section 5.11, "As amended (α₂)": the catalogue's table "The amendment of 2026-12-15" is its worklist; the words, forms and settings it adds and removes; the corpus sources that write `auto(free)` for a value or the tradeoff form; and the catalogue's "Last part C. Existing entries the default touches", whose candidate lists it widens and whose answers it re-pins as that part says (5.6, step 1).
  *Signal:* the validity test prints every new and changed entry as waiting, with the leaf that owns its word; no entry lists `cost-forms`; a row with `terms` or `free-took-one` is refused by name; `waiting.toml` is regenerated.
  *Prereqs:* none (α is done).

- **β (#11835). The seam is public, and the crate exists.** Section 5.1, the items marked β: the walk under a trial as a public module that reads every verdict it is asked for, with the test solver built on it; a trial that can suppose an undefined cell; what a body reads before its first trial; `Decision`, the reasons of 5.8 and the data a planning node, a solve and a report node answer, with the host's answers for them; a setter for the kind of `solves`; registration of kinds and of a resource on the host. Registers `reify-eval-solve`, with one kind at `solves` that answers the failure "not built yet", and the runner's dev-dependency.
  *Edits:* root `Cargo.toml`, `Cargo.lock`, `scripts/crate-strata.json`.
  *Signal:* scenarios I1 and I6; a scenario test on a host with the solve crate's kind reads the failure "not built yet" at an unknown.
  *Prereqs:* α.
  *Amended 2026-12-15:* nothing in its record changes. What it builds of the closed list of 5.8 is brought up to the amended list by ζ and η.

**Phase 1. What the source says, and the reference.**

- **γ₁ (#11836). What an unknown can affect.** Section 5.3: counts; the terms of an objective (by specification 2.6 as amended: a constant factor distributed over a sum) and what ties unknowns; what each objective reads directly; groups; how each `auto` is written, the `free` mark for a placement only (leaf φ reads it); what a written argument reads of another instance's unknown. `problem` carries each. The relations follow a claimed unknown through its path once leaf ψ₄ lands, which extends them. Word: `counts`.
  *Signal:* the `problem` rows of the entries that need `counts` pass: for each unknown, the constraints that count, the terms that tie, its group, and which objectives read it directly; for a placement, whether it is written `auto(free)`; both forms of each pair of the catalogue's first part list the same.
  *Prereqs:* β.

- **γ₂ (#11837). Where a gap can start, and following a cause.** Section 5.3. The walk is driven by the relation and follows a cause through the trial. Word: `gap-origins`.
  *Signal:* the rows that say which unknowns can affect a place pass; scenario test: on the `Bracket` with `let stress`, the walk under a trial gives the stress constraint's gap at `load`, and the same for the inline form.
  *Prereqs:* γ₁.

- **ε₁ (#11838). What a search reads under a trial.** Section 5.6: a unit and a cell for each term of an objective, read in whichever instance inside the owner wrote it; a second unit and a measure node for each constraint, for the four uses 5.6 names. Word: `measure`.
  *Signal:* the measure rows and the term rows of the entries that need `measure` pass; scenarios I7 and I8.
  *Prereqs:* γ₁.

- **δ (#11839). The planning node.** Section 5.4. `solves` reads `problem`, answers the groups, and declares the solves, the decision nodes and the report nodes. A group of a kind 5.12 says is not built answers the failure "not built yet" with the kind and the decision task's number. No solve is declared for an objective alone: since 2026-12-15 nothing is refused, and scenario H2 covers the kinds not built, several tied unknowns (naming μ₂) among them. Every other solve still answers "not built yet", owned by leaf ε₂. The summary reads the planning node of an instance that writes an unknown or an objective. Word: `groups`.
  *Signal:* the entries that need `groups` and no later word pass their group rows; scenarios I2 and H2.
  *Prereqs:* γ₁.

- **ε₂ (#11840). The reference: trials, fitting, and an answer for each unknown.** Sections 5.5 and 5.6 step 1: the body of a solve, laid out as rule 7 says; what is read before the first trial; parts; trials; the acceptance module, with its five outcomes; the search over listed candidates in every combination; the answers of specification 2.3 with no objective and no default, so that among fitting candidates only the closeness of an `==` chooses; the last trial. The runner loads an entry that needs a word of this PRD with the reference. Word: `reference`.
  *Signal:* the entries that need `reference` and no later word pass; scenarios I3, I5, I9, K1, K4, K7, K8 and V1. If K8 fails, the leaf builds the other layout of section 16 and records it in 5.4.
  *Prereqs:* γ₂, ε₁, δ.

- **ε₃ (#11841). The runner uses the reference everywhere, and the test solver goes.** Every entry that needed `solve-forced`, `solve-infeasible` or `nested-solve` is run with the reference: every combination of its candidates in place of the test solver's tuples. `src/test_solver/` and the feature `test-solver` are deleted.
  *Signal:* each of those entries passes with its answers unchanged, or is on the disputed list with its escalation; `git grep test_solver` finds nothing in the crate.
  *Prereqs:* ε₂.

- **ζ (#11842). Which objectives a solve uses, their ranks, and which candidate is better.** Rewritten on 2026-12-15; it built the three cases and the refusals of the old 5.7 until then. Section 5.7; specification 2.2, 2.3 and 2.6; decision D16. In the solve crate, for the reference: the terms a part uses (every term of every objective inside the owner that an unknown of the part can affect, by any route); writers and ranks; sums within a rank; rank by rank among candidates with exactly the earlier ranks' values; a rank that cannot compare, with the reasons "objectives conflict" and "objective undetermined" on the unknowns still open; the record of ranks and `settled_by`, added to the closed list of 5.8 and to the type in the instance crate's seam, whatever leaf β built; the default for one real unknown that no used objective reads directly, by the reference's stretch finder (5.6, step 1; decision D15); no ranking across candidates that differ in an unknown the default does not choose; a part with two or more such unknowns not pinned answers the failure "not built yet" naming leaf μ₂. The reference compares from the terms' cells and the measures under each trial. It removes nothing of the old engine. Word: `objective`.
  *Signal:* the entries that need `objective` and no later word pass with the reference (the lead lists them at filing from the catalogue's Needs lines), the entries of the catalogue's Last part C among them, with the lists and answers α₂ wrote; scenario R1 (`scenario_r1_ranks`). Scenario `scenario_h2_solve_refusals` is withdrawn: nothing is refused.
  *Prereqs:* ε₂, α₂.

- **η (#11843). Every reason reaches the unknown, the summary and the report.** Section 5.8, the report for a loop included: since 2026-12-15, what a decided value carries is `settled_by` (and, from the default, its stretch) and the strict-bound note, and the two new reasons reach the cell and the summary; the notes and the warning that left are not carried. Word: `solve-report`.
  *Signal:* scenarios I4, K3, K7 and H1; the entries that need `solve-report` and no later word pass their decision rows with what each carries.
  *Prereqs:* ε₃, ζ.

- **θ₁ (#11844). Leo rules Parts 1 and 2 of the specification.** DO NOT IMPLEMENT. A gate that escalates to Leo when it dispatches, with: Parts 1 and 2; every entry that was disputed and how it was settled, and any still disputed; the entries marked as resting on a proposal, each with what the reference gives; the points of Part 5 that the reference tests; the open rows the catalogue lists for him. Since 2026-12-13 it also waits on the verification gate #11881 (section 11) and brings what that check found. Since 2026-12-15 it also brings Part 5 points 4, 15, 17, 19, 21, 22 and 23 and the other PROPOSED sentences of specification 2.2 and 2.8, each with the reference's run answer on its entries; of the three statements 5.13 marked "after θ₁" before then, the note to the language specification's 10.5 is withdrawn, and the two others stand (what a solve's objectives can read from outside its instance, and which guards a solve reads before its first trial); and it brings the block "χ₂, after θ₁" of 5.13. Since the review of 2026-12-15 it also waits for the language side, leaf ψ₅: the entries of 2.8 and of point 21 need the words `claim` and `decided-below`, so with that edge Leo rules 2.8 with their run answers beside it. The session that takes the escalation writes his rulings into the specification, changes its status line for those parts, and files what the rulings change as tasks.
  *Signal:* the specification's status line names his ruling of Parts 1 and 2 and its date.
  *Prereqs:* ε₃, ζ, η, ψ₅.

**Phase 2. Searches through trials.**

- **ι (#11845). Settings.** Section 5.10: the one table; a snapshot input per setting; the decision "none found" naming a setting. Since 2026-12-15 the table starts with five rows (the cost margin is gone), and leaf μ adds its three. Word: `settings`.
  *Signal:* scenario V5 on the reference's own limit, the number of combinations it tries.
  *Prereqs:* ε₂.

- **κ₁ (#11846). A part's plain formulas as one problem.** Section 5.6: the second public module of the instance crate; the pieces of `reify-constraints` made public.
  *Signal:* scenario V6, on every part of the corpus the module calls plain; a part with a count, an inner solve or a made instance between an unknown and a constraint is marked not plain.
  *Prereqs:* γ₁, ε₁.

- **κ₂ (#11847). The discrete search.** Section 5.6. From this leaf on the runner compares the searches with the reference on every entry whose unknowns are all discrete and whose lists hold every candidate, and a property test does the same over generated models in every order. Word: `discrete-search`.
  *Signal:* the entries that need `discrete-search` and no later word pass with no candidates listed, a count that is an unknown among them.
  *Prereqs:* κ₁, ζ, ι.

- **λ (#11848). The real search: a candidate that fits, and the best rank by rank.** Section 5.6: the best rank by rank, each rank among the candidates with exactly the earlier ranks' values, as a tested claim; one search and one verdict per rank that has more than one candidate left (amended 2026-12-15; it was "the best by a written objective"). Word: `real-search`.
  *Signal:* the entries that need `real-search` and no later word pass with no candidates listed, each real value within the tolerance the search states, nested ones among them; the entries for a strict bound and for a side with no bound pass; scenarios V2 and V3; the entry `nested-only-fitting-point` answers "none found" and names `len + k == 50mm`.
  *Prereqs:* κ₁, ζ, ι; since 2026-12-14 also the verification gate #12000 (section 11.1).

- **μ (#11849). The default for one real unknown, with the searches, and whether a real unknown has one best value.** Rewritten on 2026-12-15; it was the default by the largest smallest slack. Section 5.6 (the search: a window, a trial at each edge the range setting gives, five trials where interval arithmetic shows the whole window fits, otherwise a scan with each change located by halving); "none found" where a stretch reaches the edge of the range setting, naming the missing bound; the verdict, unknown by unknown, on whether the `==` comparison and the objectives leave one value (a second search from other derived points; per rank where ranks exist), two candidates shown, each tried; the entry for a one-sided `auto` the compiler cannot prove (`2 * t >= 10mm`: "none found", upper edge, no bound above); the three settings of 5.10 added to leaf ι's table; a decision the default gives carries its stretch. A part with two or more such unknowns not pinned answers the failure "not built yet" naming μ₂. Word: `default-search`.
  *Signal:* the entries that need `default-search` and no later word pass, each real value within the tolerance the search states and within it of the reference's value on the same entry; the `Slot` root answers 10.5 mm with `default_scan_steps` at 32 and at 64; scenarios V2 and D1 hold for it.
  *Prereqs:* λ, α₂.

- **μ₂ (#12086). The default for several tied real unknowns: rooms.** Added 2026-12-15. Section 5.6; specification 2.2, "Third", as ruled on 2026-12-14 ("Rooms, confirmed when built"), to be confirmed at gate θ₂. A room by a line search through trials along one unknown; the reference's side (each listed candidate's rooms by halving, the listed candidates ranked); the search (the largest smallest room, then the next, from points derived from the problem); rooms of different dimensions never compared; "not unique" with two candidates shown. It removes the failure "not built yet" of ζ and μ. Word: `rooms-search`.
  *Signal:* the rows of `several-tied-unknowns-are-not-built-yet-until-rooms` that need `rooms-search` pass (`Holes` 10, 20 and 30 mm; `Corner` 33.3 mm each; `Rail` 800 mm and 1 mm; `Sleeve` and `Lever` not unique; `Pair`; the `w == 2 * t` plate), every one with basis "confirmed when built" or PROPOSED until gate θ₂. A leaf that cannot make a row ruled as shown pass disputes it (section 6) and does not edit it.
  *Prereqs:* μ.

- **ν (#11850). The cost forms of the language specification's 10.8.** Cancelled on 2026-12-15 by Leo's ruling ("Remove both"): no margin is added to a `Money` objective, and `cost_robustness_tradeoff` is refused (leaf ψ₁). Its word `cost-forms` is retired. Its dependents ξ and ω keep, and lose the edge.
  *Signal:* none: cancelled.
  *Prereqs:* none: its edges onto λ and #11678 go with it.

- **ξ (#11851). Discrete and real unknowns in one part.** Since 2026-12-15: no margin, so the `Money` twin `DCM4Money` answers `up` true and `t` 3.0; combinations compared by the `==` comparison and the objectives only; a mixed part with two or more default's unknowns not pinned answers "not built yet" naming μ₂. Word: `mixed-search`.
  *Signal:* the entries that need `mixed-search` pass, the two tracked fixtures' models among them.
  *Prereqs:* κ₂, μ.

- **π₁ (#11852). Cancelling.** Section 5.9.
  *Signal:* scenario K5.
  *Prereqs:* λ.

**Phase 3. The scope by the switch.**

- **ρ (#11853). The sweep: every tracked solve gets an answer.** INTEGRATION GATE. A test that compiles every tracked `.ri` source outside the corpus that writes an `auto` through the second output, loads it on a host with the solve kinds, and asks for every unknown's decision. It commits a table and `docs/notes/solve-sweep-report.md`. Each unknown is in exactly one class: decided; no value fits; not unique; objectives conflict; objective undetermined; none found, with what stopped the search; "not built yet", with the kind and the owner; blocked, with what blocks it and the task that owns that (a geometry member, #10611; a member at or below an else branch, #10648; a port body's constraint, #11763); or, since 2026-12-15, "changes at the switch, by a ruling": a source the second output refuses for one of the objectives rulings, with the code. A gate test fails when an unknown's class differs from the table. The report lists the sources whose answer changes at the switch by a ruling, and the counter totals of the run.
  *Signal:* the committed table, which puts every source the second output refuses for one of the objectives rulings in a class of its own, "changes at the switch, by a ruling", with the code (leaf ψ₁'s refusals, and leaf ψ₅'s compile error "can choose nothing", which refuses the two whole-model examples until their claim lines are written at the switch). The leaf escalates with the list of unknowns that answer "none found" by a setting's limit, and of any it cannot put in a class.
  *Prereqs:* ε₃, η, ξ, μ₂, ψ₅, ψ₆.

- **σ (#11854). What solves cost.** The core's counters on the nested models of the catalogue (as the amended catalogue names them) and on the sweep: body runs of solves, trials, store lookups, fresh and after an unrelated edit, and the share of discrete parts; and, on the nested models of the default, outer trials times inner trials with and without the five-trial path of leaf μ's search. Written to `docs/notes/solve-cost-report.md`. Times are reported and never asserted.
  *Signal:* the committed report; it says whether core task #10894's trigger is met.
  *Prereqs:* ρ.

**Phase 4. Speed, and one step of power.**

- **ο (#11855). The real search's own arithmetic.** Section 5.6 step 3: the stepped search's second evaluator, in a section on a registered resource; one trial accepts; a proposal turned down falls back to the search through trials and is counted.
  *Signal:* scenario V4; leaf ρ's table is unchanged; `docs/notes/solve-cost-report.md` gains the trials per solve before and after on the parts the flat problem covers whole.
  *Prereqs:* σ.

- **π₂ (#11856). Progress.** Section 5.9.
  *Signal:* scenario H3.
  *Prereqs:* ο; core task #10574.

- **τ (#11857). The one point that fits.** Section 5.6 step 4. Word: `nested-point`.
  *Signal:* the rows of the entry `nested-only-fitting-point` that need `nested-point` pass: 48 mm and 2 mm with the searches, as with the reference.
  *Prereqs:* ο.

- **θ₂ (#11858). Leo rules Parts 3 and 4 of the specification.** DO NOT IMPLEMENT. A gate that escalates to Leo when it dispatches, with: Parts 3 and 4; the rest of Part 5; what leaves κ₁ to τ disputed; the sweep's table and the cost report. Since 2026-12-15 it also brings the rooms models with run answers (Part 5, point 20, with `Pair` and the `w == 2 * t` plate) and Part 5 points 14 and 18, and, unchanged, the one-sided `auto`.
  *Signal:* the specification's status line names his ruling of Parts 3 and 4 and its date.
  *Prereqs:* ρ, σ, ο, τ, μ₂.

**Phase 5. What waits for the geometry and compute kinds.**

- **υ (#11859). A constraint or objective over a measured shape or an FEA result.** Named now and built when the kinds of task #10611 exist. The real search reads such a result through trials. Requirements: the result's kind declares its tolerance, and the solve declares a tolerance for each unknown it decides from such a result; the duty Leo ruled, tested by perturbing the result within its tolerance on problems whose binding constraints are known; which node a search reads for an FEA call written inside a constraint's own expression. The body does not claim determinism.
  *Signal:* the sweep's seven definitions move from blocked to an answer; the entry `nondeterministic-result-duty-away-from-the-edge` passes.
  *Prereqs:* ρ; task #10611 and the leaves its decomposition names.

- **φ (#11860). Pose unknowns.** `at auto`, solved from realized shapes by the existing pose solver (`relate_solve`, which is public and takes realized data), proposed and then accepted by a trial (decision D4). The same requirements on tolerance and on the duty. A seed written inside an `auto` is used or reported.
  *Signal:* the sweep's 23 placements move from blocked to an answer.
  *Prereqs:* ρ; task #10611 and the leaves its decomposition names.

**Phase 6. The documents, and the close.**

- **χ₁ (#11861). The contract and the language specification say what was ruled.** The rows of 5.13 that restate a ruling, through the merge queue.
  *Signal:* the amended sentences on main; the anchor lint and the keyword test pass.
  *Prereqs:* none.

- **χ₂ (#11862). The contract, the language specification and the instance plan say what Leo ruled of the specification.** The rows of 5.13 marked "after θ₁", in the words of his ruling at that gate, and the instance plan's section 5.6 and 5.4. Since 2026-12-15 its row for a note to the language specification's 10.5 is withdrawn, and its clause on what an objective can read is reworded as 5.13 has it. It also writes the block "χ₂, after θ₁" of 5.13: the PROPOSED statements of the objectives rulings that χ₃ does not write (in the language specification's 2.9, what a path may name and that a collection hop is not accepted yet; in 8.7, two assignments in one body; in 10.4, a sum across writers; in 10.5, the hint on a violated constraint; in 10.7, what settled each value), each in the words Leo rules at θ₁.
  *Signal:* the amended sentences on main.
  *Prereqs:* θ₁.

- **χ₃ (#12083). The contract, the language specification and the instance plan say what Leo ruled of objectives.** Added 2026-12-15. The block "χ₃" of 5.13, through the merge queue: the language specification's 2.9, 8.7, 9.3 (the free half and the tiebreaking rule; never its sentence on a one-sided strict `auto`), 10.4, 10.5, 10.6 step 3, 10.7, 10.8 and appendix 18; its 8.9 category 3 untouched; the contract's section 8 and Parts C and E; the instance plan's 5.6 item 4 and 5.7. It writes only what Leo ruled; the statements the specification marks PROPOSED in those places are χ₂'s, after θ₁ (5.13, the block "χ₂, after θ₁"). It appends to the contract's amendment log, so it rebases on any branch that does (`task/10573` and `task/10574` on 2026-12-15).
  *Signal:* the amended sentences on main; the anchor lint and the keyword test pass.
  *Prereqs:* none.

- **ω (#11863). Close.** The terminal stamp of this PRD and its manifest, as the project's rule for a PRD's close requires.
  *Signal:* the committed header.
  *Prereqs:* every other leaf, those added on 2026-12-15 included; ν counts as cancelled.

**Phase 7. The language side of the objectives rulings** (added 2026-12-15).

- **ψ₁ (#12084). The second output refuses `auto(free)` for a value and `cost_robustness_tradeoff`.** Section 5.7; decision D14. Beside `crates/reify-eval-source/src/auto_placement.rs::rejections`: an `ExprKind::Auto { free: true, .. }` at a value site (a `param` default, a typed `let`, an assignment in braces, a constructor argument, a connect parameter) is an error with a new code; a type argument and a placement written `auto(free)` are untouched; a `minimize` or `maximize` whose expression is a call of `cost_robustness_tradeoff` is an error with a new code. The codes go in `crates/reify-core/src/diagnostics.rs` ("Origin: the second output"), and `crates/reify-eval-source/tests/sources_that_stop_compiling/rulings.rs` maps them to these rulings. The old compiler is not touched. Word: `refused-forms`.
  *Signal:* the entries `free-auto-on-a-value-is-a-compile-error`, `cost-robustness-tradeoff-is-not-accepted` and `free-auto-type-argument-and-placement-forms` pass their compile rows; scenario S1.
  *Prereqs:* α₂.

- **ψ₂ (#12082). A dotted path in a sub's braces: the grammar, the GUI's grammar mirror, the syntax tree.** Decision D17. `tree-sitter-reify/grammar.js` (`param_assignment.name`, and `derived_param_assignment.name`, widen to a dotted path; `named_argument` does not), `gui/src/editor/reify.grammar` with its corpus pins, `crates/reify-ast/src/decl.rs` (the override's name becomes a structured path, never a dotted string), `crates/reify-syntax/src/ts_parser.rs`, and every other reader of the override's name that changes with the syntax tree's type: `crates/reify-ast/src/member_exprs.rs`, `crates/reify-compiler/src/connect.rs`, `crates/reify-compiler/src/import_headers/name_uses.rs`, `crates/reify-eval-source/src/unit.rs` and `crates/reify-eval-source/src/auto_placement.rs`, and the builders of `crates/reify-test-support` that make a sub's overrides. In the old compiler (`crates/reify-compiler/src/entity.rs`) a path of two or more hops is a coded error, "a path in a sub's braces is not supported on this engine yet" (a parse error today). In the second output a path of two or more hops is refused with a coded error "not built yet" until leaf ψ₃ replaces it with the path argument. So nothing lowers one silently on either engine. Its grammar is not confirmed: this leaf is the grammar work. No file it edits is on the hold list. As built (#12082): the old compiler answers a path with `AssignmentPathNotSupported`, from a module pre-pass (`crates/reify-compiler/src/compile_builder/assignment_path_check.rs`) rather than from `entity.rs`, and the second output with `PathArgumentNotBuilt` (section 15, point 9); the grammar's node for a path of two or more hops is `assignment_path` (one name stays an `identifier`), the syntax tree's type is `reify_ast::AssignmentPath`, which also names a keyed entry's assignments and a derived sub's resets, and the second output's argument-name check (`SubArgumentNamesNoParameter`) judges one-name assignments only.
  *Signal:* `tree-sitter parse --quiet` exits 0 on a committed fixture `tests/prd-gate/fixtures/claim_by_path_surface.ri` (`sub m : Mid { leaf.t = auto }` and `sub s : Outer { mid.leaf.w = 7mm }`); `reify check` on it exits 1 with the coded error; the GUI grammar test parses it; `tests/prd-gate/fixtures/step_import_surface.ri` still fails to parse (its other new grammar), and its `MUST_ERROR_RI_FIXTURES` row stands.
  *Prereqs:* none. Task #8061 gains an edge onto it and loses the grammar and syntax-tree half from its text.

- **ψ₃ (#12085). A path argument on the new engine, for a plain value.** Specification 2.8; decisions D18 and D19. Second output: an argument's parameter becomes a path, resolved hop by hop over the member tables; coded errors for an unknown hop (naming the hop and its type), a hop that is a `let`, a value or a port, a last name that is a `let`, a `priv` sub, and a hop that is a list or keyed collection ("not accepted yet", naming the decision task of section 11). Instance layer: the parameter at the end of the path reads the argument written furthest out, then the next one in, then its default; the instances in between carry it; an instance given a path argument differs in content from one that is not. Two assignments to one target in one braces body: a warning of the second output (its first warning; the channel is added here), and the first wins, for a name and a path alike. "The first wins" is for unguarded repeats: several assignments to one target of which any is guarded stay as built, where `crates/reify-eval-instances/src/written_arguments.rs::WrittenArguments::for_parameter` answers `SeveralGuarded`, the unbuilt `SeveralGuardedArguments`. A path through a guarded sub: where a sub on it is absent, the built-in verdict on the arguments of the sub the braces are written on is violated, naming the absent sub and the guard to write; undetermined where its presence is; silent under a false guard of the assignment's own. Word: `path-argument`.
  *Signal:* the entries and files that need `path-argument` and no later word pass: `plain-value-by-path`; its four files hold the plain-value roots `TopP1`, `TopP1off`, `TopP1guarded` and `TopS4`, each needing `path-argument` only; the plain-value roots of `what-cannot-be-claimed-is-a-compile-error` (`TopV3Plain`, `TopXPlain`, `TopRPlain`); and `two-assignments-in-one-braces-body-warn-and-the-first-wins`. Scenario P1.
  *Prereqs:* ψ₂, α₂.

- **ψ₄ (#12087). `auto` by path: the claimed unknown.** Specification 1, "Unknown", and 2.8. Second output: the path argument marked unknown. Instance layer (`argument_unknowns.rs`, `problem_node.rs`, the site's text for a path): the unknown is a cell of its writer; the writer's `problem` lists it and the leaf's does not; where an outer claim replaces an inner `auto`, the inner writer's `problem` does not list it either; the unknown is declared under the guards on its path and under its own guard, and a hop guard that an unknown of the claimer's own group can affect is the kind that answers "not built yet" naming #11864. Leaf γ₁'s relations (counts, ties, reads directly) follow a claimed unknown through its path to the leaf's constraints and objectives. Word: `claim`.
  *Signal:* on `claim-by-path-lets-a-container-decide-at-any-depth`, `Top`'s `problem` lists `auto[m.leaf.t]` and the leaf's lists none (a `problem` row, compared when this leaf lands); scenario P2; the value rows of the entries that need `claim` pass once `objective` and `reference` are built (the later of the two leaves makes them pass or disputes them).
  *Prereqs:* ψ₃, γ₁.

- **ψ₅ (#12089). The reports on an objective that reaches below, and the hint.** Specification 2.8; decisions D14 and D20. Second output, a module of its own over γ₁'s relations: the compile error "can choose nothing" (an objective that reads directly an unknown decided below and has no unknown it can choose and no open parameter), the warning (it reads one beside something it can choose), and the compile error for an objective that reads no unknown anywhere (the old compiler's `E_OBJECTIVE_INERT`, ported without the inheritance obligation), each with a code; each message names each unknown decided below, the definition that decides it and the line that claims it, written in the objective's own definition in the form its sub is written in, and where no line can claim it, why and what to change. Judged per definition and per objective line. A compile error needs a proof, so where a read cannot be followed neither the error nor the warning is raised (specification 2.8). The hint: the report of a violated or undetermined constraint names each unknown it reads directly that is decided below, with its claim line (in the instance layer or the solve crate, with leaf η's reports). The old compiler is unchanged. Word: `decided-below`.
  *Signal:* the entries of the catalogue's Part 8 pass (`objective-that-can-choose-nothing-is-a-compile-error`, with the ruled text on model 1; the warning entry; `objective-that-reads-no-unknown-is-a-compile-error`; `limit-that-holds-gives-no-hint`), and the hint row of `two-walls-claimed-let-an-assembly-limit-count`; scenario S2.
  *Prereqs:* γ₁, ψ₄, η.

- **ψ₆ (#12088). The tracked sources the objectives rulings change.** Section 5.7, "The tracked sources"; decision D14. No tracked source changes before the switch. The leaf commits: (1) `docs/notes/sources-the-objectives-rulings-change.md`, a dated list for task #10551: each tracked `.ri` source and each Rust test the rulings change, what it needs (drop the word `free`; an objective; a bound; a claim line; deletion with its tests; a number that changes), and who reads it; the seat return of 2026-12-15 (section 18) is its starting list, and the leaf derives it again at its own commit; (2) corpus entries, theme `solve-sources`, one per source whose change is more than deletion, holding the source as it will read after the switch with its answers by the rulings (basis FOLLOWS; a leaf that finds an answer wrong disputes it); (3) the generator of `docs/notes/instances-sources-that-stop-compiling.md` knows the new codes (with ψ₁). Word: `tracked-sources`.
  *Signal:* the committed note; the `solve-sources` entries pass, or wait with their owners named. (Leaf ρ, which waits on this leaf, puts each source the second output refuses for one of these rulings in its class "changes at the switch, by a ruling"; that is ρ's signal.)
  *Prereqs:* ψ₁, α₂.

### 12.3 Order

Rewritten on 2026-12-15. α and χ₁ started at once and have landed. α₂, ψ₂ and χ₃ start at once. β follows α, and γ₁ follows β. Three leaves follow γ₁: γ₂, ε₁ and δ. γ₂ and ε₁ both add rows to the host's answers (`host/answer.rs`) and a word to the runner's list, and both extend the second output; they serialise on those files. ε₂ follows γ₂, ε₁ and δ. After ε₂: ε₃, ζ and ι, each in its own file of the solve's body or of the runner; ε₃ and ι both touch the runner's `solving.rs` and serialise on it; ζ also follows α₂. η follows ε₃ and ζ, because ε₃ removes the feature whose attributes sit in `decision.rs`, which η rewrites. θ₁ reaches Leo after ε₃, ζ, η and ψ₅ and after the verification gate #11881 (section 11), and χ₂ follows it. κ₁ follows γ₁ and ε₁ and can run beside the reference. κ₂ and λ follow κ₁, ζ and ι, and λ also follows the verification gate #12000 (section 11.1); μ and π₁ follow λ, and μ also follows α₂; μ₂ follows μ; ξ follows κ₂ and μ. ν was cancelled. The language side runs beside all of this: ψ₁ follows α₂, and ψ₆ follows ψ₁; ψ₃ follows ψ₂ and α₂; ψ₄ follows ψ₃ and γ₁; ψ₅ follows γ₁, ψ₄ and η. ρ follows ε₃, η, ξ, μ₂, ψ₅ and ψ₆; σ follows ρ; ο follows σ; π₂ and τ follow ο. θ₂ reaches Leo after ρ, σ, ο, τ and μ₂. υ and φ wait for the geometry and compute kinds. ω is last.

The longest chain before the sweep: α, β, γ₁, γ₂, ε₂, ζ, λ, μ, μ₂, ρ, ten leaves as before, with μ₂ beside ξ (α, β, γ₁, γ₂, ε₂, ζ, λ, μ, ξ, ρ is as long). The sweep also waits on the language side through ψ₅ and ψ₆: α, β, γ₁, γ₂, ε₂, ε₃ (or ζ), η, ψ₅, ρ is nine leaves, one shorter, and ψ₆ waits only on ψ₁ and α₂. The longest chain before gate θ₁ is α, β, γ₁, γ₂, ε₂, ε₃ (or ζ), η, ψ₅, θ₁, nine, with the verification gate #11881 beside ψ₅; before the review of 2026-12-15 added the edge onto ψ₅ it was eight. Neither new edge makes a cycle: ψ₅'s own prerequisites (γ₁, ψ₄, η, and through them ψ₃, ψ₂, α₂, ε₃, ζ, ε₂ and the leaves before) reach neither θ₁ nor ρ.

### 12.4 The manifest

`docs/prds/solve-on-the-core.capability-manifest.md` and its YAML twin were written when this PRD was decomposed. Each leaf's bindings are of five sorts: a capability the leaf builds, bound to a check that its word is in the runner's list, that a scenario's test exists, or that a file exists; a capability an earlier leaf builds; a capability of another plan's task; substrate on main, bound by a pointer; and a failure or a refusal the leaf makes fire, bound to the catalogue entry that pins it.

### 12.5 What the decomposition changed

The plan above was filed on 2026-12-13 by a team: three seats drafted the task records, one the capability manifest, and a critic read the batch against this text. Where a task differs from the text that Leo approved, this section says so, and the task is right. Nothing here changes a ruling or an expected answer.

- **Two runs of one entry.** An entry that lists candidates is run with the reference as soon as every word it needs that is not a search's word is built; its run with the searches waits for every word but `nested-point`. A row is compared in each run that is ready: a real value exactly with the reference and, with the searches, within the tolerance a search states. The word `nested-point` gates rows and not a run: the row marked "before `nested-point` is built" is compared until leaf τ builds the word, and the rows that need it from then on. The runner's rule until now was that an entry runs only when every word it needs is built, under which most entries would not have met the reference before gate θ₁. Leaf α builds the change (section 5.11).
- **Which entries are a leaf's signal** is computed from each entry's `Needs` line and the order of 12.3, and is in each task's text. Leaves γ₁, γ₂ and ε₁ release no entry on their own landing, because every entry that needs their word also needs `reference`, `objective` or a search's word: their signals are their scenarios (I7, I8) and a test of their own over the corpus's models, named in each task. Four entries have neither candidates nor a search's word and run when their words land: `structure-controlled-by-same-solve-unknown` at δ, `objectives-from-two-places-on-one-solve-refused` (which the amendment of 2026-12-15 renamed `user-objective-ranks-before-the-used-parts-own`) and `objective-undetermined-under-fitting-trial` at ζ, and `braces-constructor-auto-stays-compile-error`, which runs from α.
- **An entry that needs the words of two leaves neither of which waits for the other** runs when the later of the two lands, and that leaf makes it pass or disputes it. Twenty entries that pin what a decision carries (`solve-report`, leaf η) and need a search are of this kind.
- **Scenario names.** The ids H1, H2 and H3 of section 10 already name tests of the instance plan. This PRD's are `scenario_h1_solve` (η), `scenario_h2_solve` (δ) with `scenario_h2_solve_refusals` (ζ), and `scenario_h3_solve` (π₂). Added on 2026-12-15: the ids S1 and S2 already name tests of the instance plan (`scenario_s1`, `scenario_s2`), so the six scenarios of the objectives rulings are named in full: `scenario_r1_ranks` (ζ), `scenario_p1_path_sharing` (ψ₃), `scenario_p2_claimed_leaf_problem` (ψ₄), `scenario_s1_refusals_leave_old_compile` (ψ₁), `scenario_s2_message_lines_compile` (ψ₅) and `scenario_d1_stretch_no_start` (μ).
- **A word for leaf υ.** The entry `nondeterministic-result-duty-away-from-the-edge` needs the instance plan's word `geometry`, which task #10611's leaves build before υ can start. Leaf α adds a word `result-in-solve`, owned by υ, so that the entry waits for υ.
- **A second mixed fixture.** Leaf ξ's signal names both tracked fixtures; the catalogue carries one. Leaf α adds the second (`tests/prd-gate/fixtures/discrete_mixed_money.ri`) as an entry with the answers its test asserts today, basis PROPOSED, needing `mixed-search`, `cost-forms` and `solve-report` beside the words its real and discrete unknowns need.
- **Until a later leaf lands,** a part that needs it answers the failure "not built yet" naming that leaf's task: a written objective or the default before ζ; the default over real numbers before μ; a part mixing discrete and real unknowns before ξ.
- **Settings.** One snapshot input per setting, read only by the bodies whose search uses it, so that a setting is in the key of the solves it bounds and no other. An entry's `[settings]` table names a setting by the name the table of leaf ι holds.
- **What κ₁ makes public** in `reify-constraints` is listed in its task as a starting list, through re-exports at the crate's root, with the modules kept private; the leaf records the final list in 5.6.
- **Counting trials.** The core's counters hold no count of views opened, and this PRD changes nothing in the core, so leaves ρ and σ count trials in the solve crate.
- **Which rows of 5.13 each of χ₁ and χ₂ makes** is listed in their tasks. Only a change to Part A of the contract gets a row in its amendment log.
- **Pose unknowns before leaf φ.** Leaf δ's planning node gives a group with a pose unknown the failure "not built yet" naming leaf φ's task, so in leaf ρ's table the 23 placements are in that class until φ lands, where 12.2 says "blocked"; a group that mixes pose and real unknowns names the decision task.
- **Who makes the runner load an entry on the solve kinds.** Leaf δ, for every entry that needs a word of this PRD, because its one entry must answer from the planning node; leaf ε₂ then gives such an entry's candidates to the reference. Leaf β's seam includes a public way to load a program with snapshot inputs another crate defines, which the candidates and the settings use.
- **The runner's side of an answer.** Leaf α's loader reads every expectation form; the comparison of a form with the host's answer is written by the leaf that builds that answer.
- **Scenario I6** tests the public walk through the test solver, and is deleted with the test solver by leaf ε₃, which also moves the instance plan's solve scenarios (`scenario_s2` to `scenario_s10`) onto the reference.
- **Scenario V5 for the cost margin** (leaf ν) shows that the margin is read from the setting: the value moves with it and back. The margin is not a count that ends a search, so no "none found" follows from it.
- **Leaf σ adds a scenario** of an assembly with 1, 2, 4 and 8 nested solves after an unrelated edit, which is what core task #10894's trigger asks to see.
- **Leaf ρ's escalation** carries four lists: unknowns that answer "none found" by a setting's limit; unknowns it cannot put in a class; unknowns the old engine decides and the sweep does not (section 16); and sources whose answer changes by a ruling.
- **Gate θ₁ also brings** the three statements 5.13 marks "after θ₁", and the decisions of section 7 that rest on a PROPOSED statement of the specification (D6; D13 points 4 and 5).
- **Citations of #10610 in source,** the design milestone that closes with this decomposition, are re-pointed by the leaf that edits each file: β in the instance crate, γ₁ in `sub_placement.rs`, λ in `reify-constraints`, α in the corpus's prose.
- **Withdrawn or changed on 2026-12-15, by the amendment** (section 18): scenario `scenario_h2_solve_refusals` (ζ) is withdrawn, since nothing is refused; scenario V5 for the cost margin goes with leaf ν; the second mixed fixture no longer needs `cost-forms`, and its `t` is 3.0.
- **Added on 2026-12-14, by Leo's ruling of escalation esc-11874-3.** Gate θ₂ (#11858) also brings the language specification's 9.3 on a strict `auto` bounded on one side, with whether that compile-time error stays on the new engine, and its 8.9, category 3 of the candidate errors; leaf μ (#11849) adds an entry for a one-sided `auto` that the compiler cannot prove; the decision task #11864 carries a fifth question, a warning of possible loops from declarations. Task #11874 made the contract and language-specification changes he approved that day.

**Added on 2026-12-15.** The plan was amended with Leo's rulings on objectives: nine leaves added (α₂, μ₂, ψ₁ to ψ₆, χ₃), ζ and μ rewritten, ν cancelled, and other leaves amended in places, as 12.2 marks each. Section 18 says what changed, on whose rulings, and who reviewed it; the task records are rewritten from 12.2, and where a record and 12.2 differ after that, this section will say so.

## 13. Every item of the specification, and the leaf that builds it

| Specification | Built by |
|---|---|
| 1: owner, inside an instance | the instance plan, built |
| 1: affect, counts | γ₁ |
| 1: cause | γ₂ |
| 1: group | γ₁ and δ |
| 1: given, read before the first trial; cycle | ε₂ |
| 1: link, part | γ₁ for the ties; ε₂ for the split |
| 1: trial, nesting | ε₂ |
| 2.1: fits, left out, turned down, shows nothing; a failure that blocks | ε₂ |
| 2.1: a solve inside that answers "none found" | λ, the first leaf whose search can |
| 2.2 first: an `==` met as closely as possible | ε₁ and ε₂ for listed candidates; λ over real numbers |
| 2.2 second: used objectives (inside the owner, by any route) | γ₁ for the relations; ε₁ for a term's cell; ζ; λ over real numbers |
| 2.2 second: writer, before, rank; within a rank; between ranks, exact | ζ; λ over real numbers |
| 2.2 second: a rank that cannot compare | ζ; η for the reasons |
| 2.2 third: the default for one real unknown, only where no used objective reads it | ζ for listed candidates (the stretch finder); μ over real numbers; ξ for mixed parts |
| 2.2 third: the default for several tied unknowns (rooms) | μ₂; until then "not built yet" from ζ and μ |
| 2.3: no value fits, decided, not unique unknown by unknown | ε₂ |
| 2.3: what settled a decided value; a part's ranks; the reasons "objectives conflict" and "objective undetermined" | ζ; η to the cell, the summary and the report |
| 2.3: `auto(free)` is not accepted for a value | ψ₁; γ₁ for the mark on a placement |
| 2.3: just inside a strict bound; no bound on that side, a stretch of the default included | λ; μ for the default |
| 2.3: an unknown whose presence is undetermined | ε₂ |
| 2.4: nesting | ε₂, scenario I9; λ for a search that follows the inner answer |
| 2.5: loops, and their report | γ₁ for what an argument reads; δ for the report node; η for the report |
| 2.6: terms of a sum, a constant factor distributed; a term that is not a sum ties its unknowns; rewrites | γ₁, ε₁ and ζ |
| 2.7: the three failures | δ and ε₂; ζ and μ for several tied unknowns until μ₂ |
| 2.8: a claim by path; a plain value by path; what a path names; the outermost holds; a guarded hop | ψ₂ (the form), ψ₃ (a plain value), ψ₄ (`auto`); γ₁ through ψ₄ for the relations |
| 2.8: the reports; the hint on a constraint | ψ₅ |
| 2.2, 2.3 and 2.8, written into the language specification and the contract | χ₃ for what is ruled; χ₂, after θ₁, for what is PROPOSED (what a path may name, a collection hop, two assignments in one body, a sum across writers, the hint, what settled a value) |
| Part 3: C1 | ε₂, rule 5 |
| Part 3: C2, C3 | exact in ε₂ and κ₂; tested in λ, μ, μ₂, ξ |
| Part 3: C4 | ε₂, λ |
| Part 3: C5 | scenarios K2, V2; υ and φ for the duty |
| Part 3: C6 | scenario I9 |
| Part 3: real values and their tolerance | λ; α for the expectation form |
| Part 3: power | ρ |
| Part 6, 2026-12-12: settings; best point; cancelling and progress; cold starts | ι; λ; π₁ and π₂; λ |

## 14. Design invariants

The project's invariants (`docs/legibility/design-invariants.md`), walked against this sketch.

| Invariant | Where it bears | How it is met |
|---|---|---|
| `undef-has-provenance` | an unknown with no value | leaf η: the solve's reason reaches the cell; today it is dropped |
| `error-severity-exits-nonzero` | no surface runs these kinds yet | every decision without a value, and every failure, has a class or is counted as failed in the summary (5.8), which is what `check` will read (#10551) |
| `declared-intent-consumed-or-diagnosed` | an objective that can choose nothing; one that reads an unknown decided below beside what it can choose; a claim by path that reaches nothing; two assignments to one target in one braces body; `auto(free)` on a value; `cost_robustness_tradeoff`; a seed written inside an `auto`; a setting | a compile error naming the lines to write (ψ₅); a warning naming the line (ψ₅); the built-in verdict on the arguments, violated where a sub on the path is absent (ψ₃); a warning, the first assignment winning (ψ₃); compile errors (ψ₁); used or reported by leaf φ; a setting no search reads is refused by the settings table. Amended 2026-12-15: the failure that named refused objectives, the note for a container's objective and the warning that `auto(free)` took one are gone |
| `indeterminate-attributable-transient` | a constraint left out of a choice; an unknown with no value | each is undetermined with a cause and a class. "None found" says what would clear it: a setting, a bound, a search that does not exist yet. "Objectives conflict" and "objective undetermined" name the objectives and the cause |
| `placeholders-owned-and-loud` | "not built yet"; "blocked"; a waiting entry | each names its owning task or leaf, several tied unknowns naming μ₂; the waiting counts are committed; the sweep's table holds every "not built yet" and every blocked unknown |
| `diagnostics-carry-codes` | every new failure, note and warning; the codes added on 2026-12-15 for the two refusals, each error a path can give, the warning for two assignments, the compile error "can choose nothing", the warning beside it, the compile error for an objective that reads no unknown, and the old compiler's "not supported on this engine yet" | rule 7; each new code in `crates/reify-core/src/diagnostics.rs`, "Origin: the second output" except the old compiler's |
| `module-sccs-only-shrink` | the new crate; the instance crate's two new public modules | rule 10 |

## 15. Open questions (tactical; decided by the leaf named)

1. **How an expectation writes a decision and what it carries** (α).
2. **Which spaces the steps of a solve, a decision node, a report node, a term's cell and a measure use, and whether a measure is a child of its constraint or its sibling** (δ, ε₁).
3. **How the dev-dependency is wired if the workspace's feature-union crate objects** (β). The fallback is a small runner target in the new crate that reuses the instance crate's runner as a library module behind a feature.
4. **The form of the simplex search's interface** (λ): what it asks for and what it is told.
5. **The sweep's table format, how a source with several roots is asked, and whether part of the sweep runs in the offline lane** (ρ). If the sweep adds more to the merge gate than the instance crate's tests cost today, ρ keeps a committed sample on the gate and moves the rest to the offline lane, and says so in its report.
6. **What the measure holds for a connective that is not `and`** (ε₁): the existing residual code has a form for `or` and for an implication.
7. **How the flat problem's module reaches a unit** (κ₁): `problem` carries each constraint's and each cell's unit key, or the module reads the member tables.
8. **The row form for a part's `ranks`** (α₂, with ζ): how an expectation writes a rank's terms and what the rank did, and how `settled_by` names a rank.
9. **The names of the new codes** (ψ₁, ψ₂, ψ₃, ψ₅), and their messages beyond what the rulings and the catalogue fix.
10. **How the loader defers parsing an entry that needs the path form** (α₂): by the word `path-argument`, before ψ₂ lands.

## 16. What is not settled, and what would settle it

- **The specification's text.** Its Part 5 lists twenty-three points. Settled by gates θ₁ and θ₂.
- **What the objectives rulings left PROPOSED** (specification Part 5, points 15 to 23). Point 15, a rank counts the writers of used objectives, so a pass-through wrapper adds none: gate θ₁. Point 16, a claim through a collection: the decision task of section 11. Point 17, the candidate with most room where the objectives leave part of a stretch: gate θ₁. Point 18, a rank whose objective presses on a strict bound, followed by a later rank or the default: gate θ₂. Point 19, the reference's stretch finder: gate θ₁. Point 20, rooms where an `==` ties the unknowns (`Pair`, the `w == 2 * t` plate): gate θ₂. Point 21, "reads directly" through a guard or a count, and the exact conditions of the compile error and the warning: gate θ₁. Point 22, "best for every objective" within a rank read as every sum: gate θ₁. Point 23, a part made by an argument written in braces: gate θ₁.
- **Whether the five-trial path of leaf μ's search is available.** It needs interval arithmetic on the flat problem to show that every comparison holds over a whole window; that is inferred from the header of `hc4.rs`, not read in its body. If it is not available, every plain part costs a scan (about 35 trials in place of 5), and the nested products of 5.6 rise about sevenfold. Settled by leaf μ, and reported by leaf σ.
- **Every trial count in 5.6 and 5.10 is an estimate.** The counts were worked by hand from the formulas, and the scan settings 32 and 8 were chosen, not measured. Settled by leaves σ and ρ, which commit the counters.
- **Whether the old compile, run as the resolver, lets an entry with a `minimize` beside a `maximize`, or objectives of two dimensions, through to the second output.** The old compiler raises `ObjectiveConflict` and `E_OBJECTIVE_MIXED_DIMENSION` per definition, and the second output does not forward them; whether such an error stops the resolver from giving the second output what it needs was not checked. The entries `two-parts-of-opposite-sense-in-one-rank` (in part) and `one-rank-with-two-senses-or-two-dimensions` depend on it. Settled by leaf ζ, which narrows nothing of the old compiler and disputes an entry it cannot load (section 6).
- **Whether leaf ψ₂'s coded error in the old compiler leaves the resolver output the second output needs** for an entry that writes a path. The old compile runs as the second output's resolver, and from ψ₂ on it raises an error for a path of two or more hops; whether that error stops it from giving the second output the member tables and names it reads was not checked. Every entry of the catalogue's Part 6 rests on it. Settled by leaf ψ₃, which escalates if the old compile's error blocks the second output.
- **The pass of 5.3.** A starting form. Settled by leaves γ₁ and γ₂ under the entries.
- **Whether a decision node declared by the planning node keeps every ring answer.** The core decides whether a solve follows an outer trial by what it took in, and treats an unknown as a place that reads its opener. Here the unknown's cell reads a decision node that reads the solve. It can first be seen when a solve runs. Settled by leaf ε₂, scenario K8, on the two entries that pin a ring (`braces/braces-constraint-reads-sibling-solved-value`, `unknowns/sibling-or-self-result-arguments-cycle`). If it does not hold, each solve declares its decision nodes from its own result, as the test solver does, the planning node passes each unknown's step to its solve, and ε₂ records the change in 5.4.
- **Whether the stepped search has the power of the existing numeric solver** on the tracked sources. Nothing was run. Settled by leaf ρ: an unknown the old engine decides and the sweep does not is escalated.
- **Whether a search driven through trials reaches the tolerance it states** on problems of several unknowns. Settled by leaves λ and ρ.
- **Whether the two evaluators give the same bits.** Expected, not shown. Settled by leaf ο; if they do not, the leaf escalates with the tolerance it would need.
- **What a trial costs after #10570, and what the corpus and the sweep cost in the merge gate** once real unknowns are searched by trials. Every figure here was measured before #10570 landed. Settled by leaves ρ and σ, which commit the counters.
- **How a search reads a result that is not deterministic.** Settled by task #10611 and leaves υ and φ.
- **How many existing entries change under the reference.** The test solver tries the k-th value of every unknown together; the reference tries every combination and can find several that fit. None of the 45 entries that list candidates writes an objective, and eight were sampled, each with one fitting candidate by design. Since 2026-12-15 the reference's stretch finder also answers "none found" where a run of fitting values reaches the first or last listed value, and some existing entries list too few values or pin a listed value that is not the midpoint. The catalogue's Last part C lists those found, with each widened list and re-pinned answer, and leaf α₂ writes them; that sweep was made by hand, so it may have missed some. A leaf that meets another existing entry whose list does not bracket a stretch widens the list, never an answer, records it, and disputes the answer if it then differs (section 6). Settled by leaves ε₃ and ζ.

## 17. What the review found

Three critics read the drafts on 2026-12-13, and a seat brought the catalogue to repository form twice.

**Round 1, on draft 1.** One critic tried to refute the plan against the gates, the rulings and the code, one the specification, model by model. Both said it was not fit to put to Leo.

- **Three points went to Leo and were ruled** (specification Part 6, second dialog of 2026-12-13): the order of the searches, which draft 1 had decided and presented as a departure from the hand-off brief when it was a departure from his pick; an objective that presses on a strict bound, which draft 1 answered "not built yet" though at least eight tracked sources are of that kind; and an objective that runs to a side no constraint bounds.
- **Three substrate assumptions were false.** The core's "cycle" names no place, so the loop report had nothing to stand on. The seam a solve kind needs is the test solver's whole walk, not four types. The solver pieces to be "reused as they are" are private and take a flat problem that nothing on the new engine builds.
- **Two leaves were each several tasks**, and one had a part with no consumer for ten leaves. One gate became two.
- **The specification did not carry the rulings of 2026-12-13 through.** By its letter the model Leo ruled at 2 mm answered "not built yet", the default was not defined for a part mixing an integer and a length, and the check that a decided value fits had no candidate to try when a part decides some unknowns and not others. About a dozen sentences carried no mark. Its definition of a part was circular.
- **Decided without being flagged in draft 1, and now decisions:** a container's objective above a child (D8); a refusal as a fourth failure, now the third (D5).

**Round 2, on draft 2.** A third critic checked every finding of round 1 and hunted for faults the revision had introduced. Its verdict: close, and not yet fit. None of its findings needed a ruling.

- **The revision's own mechanisms rested on things the code does not give.** Nothing could evaluate one term of an objective, which the ruled answer for a sum behind a `let` needs: leaf ε₁ now gives each term a cell. A verdict's cause is one hop and the ruled 7.5 mm needs it followed through a `let`: leaf γ₂. The flat problem needs the instance crate's own knowledge of where a reference leads: leaf κ₁ builds it there. The second output drops whether an `auto` is free: leaf γ₁.
- **A measure inside the verdict** would have made the summary and every solve rest on measured values. It is a node of its own (D9), and the instance plan's "No measured value" stands.
- **The two documents gave three answers** for a constraint that counts and fails. There is now one, as a decision (D10).
- **Two signals could not be produced from their own prerequisites;** the document changes wrote proposed statements into the contract before Leo ruled them, and are now two leaves; the last trial of a solve was judged where it could not pass; a refusal had no node to carry it on an instance with no unknown.

**Approval.** Leo approved draft 3 on 2026-12-13, and ruled the two decisions that change an answer a designer sees (D8, D10) and the older tasks (D11) on questions of their own.

Not done: nothing was built or run, so every "expected" in section 16 stands as written there. Draft 3's own changes have had no critic; section 6 lets a leaf build this PRD's mechanism differently where the entries and scenarios hold.

## 18. The amendment of 2026-12-15

**Who asked for it, and why.** The plan was approved with interim rules for objectives, and the real ones were left to the design milestone, task #11678. Leo ruled that design from 2026-12-13 to 2026-12-15, and on 2026-12-15 chose where it is written and who writes it. He picked "Amend the solve plan (Recommended)"; the option as put: "The specification's Part 2 is rewritten with your rulings; leaves ζ (#11842) and μ (#11849) are rewritten, ν (#11850) is cancelled, and leaves are added for the language side (`auto` in a path on top of task #8061, the reports, removing `auto(free)`, the margin and the tradeoff form, the examples and fixtures). The interim rules are never built. Its close leaf is already wired to the capstone." And he picked "A fresh /prd session, as a team (Recommended)"; the option as put: "This session writes a hand-off brief (your rulings in your words, the sheet, every seat's and the critic's return, what the critic found that the plan must still settle), spawns the session, and stops. That session takes over esc-11678-1 and resolves it when the amendment or plan is committed and decomposed. The escalation stays pending until then, so the capstone's edge is not released early."

**The rulings it carries.** Each is in the specification's Part 6 in his words; they are listed here by the label of his pick.
- 2026-12-13: "Claim by path"; "Like a constraint"; "User before used".
- 2026-12-14: "Only what no objective reads"; "By what fits"; "Rooms, confirmed when built"; "All four stand" (the smaller points on the default); "Change to: remove it" (`auto(free)`, with his message of 2026-12-15).
- 2026-12-15, in the design sitting: "Remove both" (the margin and the tradeoff form); "All six stand" (the six smaller points on objectives); "Amend the solve plan"; "A fresh /prd session, as a team".
- 2026-12-15, in the amendment session (eight points in seven picks): "Keep both as they are" (the type-argument and placement forms of `auto(free)`); "The outermost line holds"; "Later, with a task" (the call form); "Checked when evaluated" (a claim through a guarded sub); "Exact" ("equally good" between ranks); "Only a real conflict" (a `minimize` beside a `maximize` in one rank, and an objective that cannot be evaluated); "A leaf of the solve plan, now" (the front half of the path form).

**Told to Leo on 2026-12-15 and not asked,** each with "say if it is wrong"; he did not object. A path ends in a parameter reached through single subs, never in a `let` (D18). A path through a collection is "not accepted yet", a compile error that says to use named subs, and the question of one unknown per element or one shared value goes to him with a task (D18). He was told task #5482, which the language specification names for braces on a list sub; that task is the indexed-sub leaf and builds no such braces, so the question is held by the decision task of section 11 instead. The new compile errors are raised by the new engine's own compile step only, and the old engine and every tracked source are unchanged until the switch (D14). A container's limit over values its parts decide only checks, and when it is violated its report names the unknowns and the lines that would claim them, with no warning at compile time (D20). The reference also tries values between two adjacent listed ones, to find where a stretch ends, and its midpoint, which widens "only tries listed candidates" (D15).

**Who did the work.** The session lead stated every decision of the amendment and the leaves. Its seats, in order:
- *path-form-reader* read task #8061, its held prerequisites and the STEP plan's path form, and how a depth-one `auto` argument is built on the new engine today.
- *removal-code* found where `auto(free)`, the margin, the tradeoff form, inheritance and the merged whole-model problem live in code, held or not, and the cheapest place for a refusal that leaves the old engine alone.
- *removal-sources* listed the tracked sources and tests the rulings change, with what each needs and who reads it, and counted them.
- *task-sweep* read every leaf's task record for sentences the rulings overtake, ν's dependents, the capstone's edges, and the older tasks the rulings touch.
- *catalogue-tracer* traced every answer of the catalogue under the rulings.
- *design-claim* designed claims by path (a guarded hop, a collection, two writers, the call form, what a path may name, the compile error and the warning, the hint, sharing) and drafted the language specification's text.
- *design-order* designed the order of objectives (writer, rank, "equally good", a conflict in one rank, terms, "reads directly").
- *design-default* designed the default for one unknown, the reference's stretch finder, the search with its trial counts and settings, nesting, and rooms.
- *catalogue-writer* amended the catalogue (`docs/prds/solve-on-the-core.corpus.md`, "The amendment of 2026-12-15").
- *prd-amender* wrote this amendment into the plan.

**The catalogue and the eight answers.** The catalogue was amended while eight points were still before Leo, each row that rested on one tagged. He answered all eight the same day, two of them otherwise than the lean (the other forms of `auto(free)` stay; a claim through a guarded sub is checked when evaluated), and a second seat rewrote those two entries and restated every tagged row's basis. No row is tagged as asked any more.

**Not done.** Nothing was built or run: no solver of the new engine exists. Every number in the catalogue, and every trial count here, was worked by hand.

**Which main.** The amendment was verified at main `54147859b3` (section 8). Main had moved to `e698fda7d7` by the time the amendment was assembled, and was still there when the critic's findings were fixed.

**Which entries are a leaf's signal.** As in 12.5, each task's text lists the entries that are its signal, computed from the catalogue's Needs lines after the critic's fixes. Where a task and 12.2 differ on which entries a leaf makes pass, the task is right: an entry runs when every word it needs is built, and the leaf whose word is the last to be built makes it pass or disputes it.

**What the critic found.** An adversarial critic (a fable seat) read the three assembled documents, this plan, the specification and the catalogue, against the rulings on 2026-12-15, and traced twenty-odd catalogue entries again. Its verdict: fit to commit once its findings were fixed; no ruling reversed; every value it traced again reproduced. Its findings, each fixed before the commit:

- A model shown to Leo, two roots of an `==`, which the default's text did not answer as shown and which had no entry.
- "Best for every objective" read as "every sum" and marked ruled. It is now PROPOSED (specification Part 5, point 22).
- Four PROPOSED statements that leaf χ₃ would have written into the language specification at once. They are now χ₂'s, after θ₁ (5.13).
- Existing corpus entries whose candidate lists the reference's stretch finder cannot use (the catalogue's Last part C; 5.6, step 1).
- Nine entries that pinned what settled a value without the word of the leaf that compares it.
- A signal of leaf ψ₃ that needed a later leaf's word.
- Three orderings: ψ₆ against ρ, and ρ and θ₁ against ψ₅ (12.2, 12.3).
- A row that pinned a warning the second output cannot give.
- The plan and the specification disagreeing on a read that cannot be followed (leaf ψ₅).

Not done: nothing was built or run. The critic did not trace again about thirty catalogue entries, and did not read the task records.
