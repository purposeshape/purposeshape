# Solving on the core

**Status:** APPROVED by Leo on 2026-12-13. Authored that day by the plan session for milestone task #10610 (escalation esc-10610-1). It was decomposed the same day into 30 tasks, #11834 to #11863, with two more outside the plan (#11864, #11865) and three verification gates filed afterwards (#11880 and #11881 that day, #12000 on 2026-12-14; section 11): section 12.2 gives each leaf's task id, and section 12.5 lists what the decomposition changed. He ruled eight points for it in three dialogs; section 7 marks each decision that is his ruling, and the specification's Part 6 has his words. Two rounds of critics read drafts 1 and 2; section 17 says what they found and what changed.

**Specification:** `docs/solve-specification.md` ("the specification"), which lands in the same commit as this PRD. It is provisional by Leo's ruling of 2026-12-12; its Part 6 records every ruling of his that this PRD builds, in his words. "Specification 2.1" below means section 2.1 of it. This PRD builds what the specification says and does not restate it.

**Catalogue:** `docs/prds/solve-on-the-core.corpus.md` ("the catalogue") lists every behavioural model this PRD is built under: a small `.ri` source and its expected answers by path. It lands in the same commit.

**Contract:** `docs/evaluation-core-contract.md` ("the contract"). **Instance plan:** `docs/prds/instances-on-the-core.md`. **Core plan:** `docs/prds/evaluation-core.md`. A task of another plan is cited by its number. The Greek labels in sections 10 to 13 are this PRD's own leaves.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `f973c930a7` (2026-12-13) by the seats named in section 8; re-locate at implementation time.

## 1. Goal

The node kinds that plan and run solves on the new evaluation core: step 4 of the migration outline in the core plan. Today an instance's `solves` child answers the failure `no-kind-supplied`, so on the new engine a design that writes `auto` has no answer. When this PRD closes, every kind of problem that the tracked sources solve today is solved by the new kinds, with the answers the specification gives.

No Reify surface uses the new engine until the session layer switches them all in one release (task #10551, "the switch"). So what can be observed when this lands is in the merge gate and in committed reports:

- Every catalogue entry passes in the merge gate: a `.ri` source compiled by the real compiler and evaluated by the real kinds on the real core, its answers compared by path. That includes the eleven corpus entries that have waited for a real solve and the open rows of eight more.
- The reference solver, which only tries listed candidates through the engine, agrees with Parts 1 and 2 of the specification on every catalogue entry it can run, or the disagreement has reached Leo and he has ruled. He rules the final text in two sittings, and the specification's status line says so.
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

## 3. Scope

In scope, in six parts:

1. **The specification as a document, and the catalogue**, in this commit; and the two gates that bring the specification's final text to Leo.
2. **What the source says about a solve's problem:** a compiler pass, in the second output, that says which constraints an unknown can affect, where a gap can start and which unknowns can affect it, which unknowns an objective's terms tie, and how an instance's unknowns fall into groups.
3. **The kinds:** a planning node per instance, one solve per group, a decision node per unknown, a report node per solve; a cell for each term of an objective and a measure beside each constraint, which a search reads under a trial; the reasons a solve may give; the reports.
4. **The solvers,** in the order Leo ruled: the reference; searches driven through trials (discrete, real, and both in one part); then the real search's own arithmetic as a step of speed that gives the same answers; then one step of power.
5. **The scope Leo ruled must work by the switch** (specification Part 6, 2026-12-12, "That line"), row by row in section 5.12, including the two rows that wait for the geometry and compute kinds.
6. **The documents:** the contract's sections 8 and 9, the language specification, and the instance plan's section 5.6.

Not in scope, with the seam to each in section 9:

- **Objectives beyond the three undisputed cases** (task #11678): how far an objective reaches, how several combine on one solve, exactly what the default is, what `auto(free)` means beyond "takes one and says so", and any change to the cost forms of the language specification's 10.8. No leaf of this PRD builds a disputed case.
- **Loop solving.** A loop between solves answers "cycle". A decision task is filed (section 11).
- **Keeping a nested solve across edits** (core task #10894) and **starting from last time's answer** (core task #10572). Both are steps of speed in the core.
- **The geometry and compute kinds themselves** (task #10611). Two leaves of this PRD wait for them.
- **Any surface:** the command line, the language server, the GUI, the agent tools, and where a setting is written (`reify.toml`, a pragma). They are the session layer's (task #10551).
- **Type arguments written `auto`.** The compiler resolves them.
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

Everything about choosing is the new crate's: the planning node, parts, what fits, the searches, which terms a part is compared by, the report. The corpus and its runner stay in `crates/reify-eval-instances/tests/`; that crate takes a dev-dependency on the new crate so that the runner's host can register the solve kinds. Cargo allows a cycle through a dev-dependency (the instance crate already dev-depends on itself), and `scripts/assert-crate-strata.py` does not count dev-dependencies.

The compiler pass of 5.3 is in `reify-eval-source`, beside `can_read.rs` and `table_reads.rs`, which it extends. The stepped real search of 5.6 is in `reify-constraints`, beside the pieces of the numeric solver it reuses; those pieces are private today, and leaf κ₁ makes public the ones named there. Decision D2 gives the reasons and the alternative.

### 5.2 The specification, and how it becomes final

The specification lands with this PRD, marked provisional. Leaves γ₁ to η build Parts 1 and 2 under the catalogue. Section 6 says what a leaf does when the text and what it builds disagree on a model: the entry goes on the list of disputed entries with an escalation to Leo, and the leaf goes on.

Two gates bring the text to Leo. **θ₁** dispatches when the reference agrees with Parts 1 and 2 on every entry it can run. It brings him those parts, every disagreement that was found and how each was settled, and the points of Part 5 that the reference tests. **θ₂** dispatches when the searches and the sweep exist. It brings him Parts 3 and 4, the rest of Part 5, and what the searches disputed. Each gate waits, by dependency edges, on the leaves named in 12.2; an entry of this PRD on the disputed list is an open escalation of the leaf that disputed it, and the gate's text tells Leo of each. Until a gate is ruled, a later leaf builds under the provisional text and the catalogue.

### 5.3 What the source says

The instance layer's `problem` node (`problem_node.rs::ProblemKind`) lists an instance's unknowns, constraints, objectives, children as data, and what its constraints read from outside, as one union. The second output already records, for each constraint that gives a verdict, what it can read (`table_reads.rs::TableReads::constraints`, built by `can_read.rs::record`), to the first step of a path. Nothing relates an unknown to a constraint, and `problem` does not carry the per-constraint reads. Two leaves add that, from the source alone, and `problem` carries it.

Leaf γ₁:

- **Counts.** For each unknown a table lists, the constraints inside the instance that it can affect: by their expression; by whether they exist (a guard, a count, a branch); or through another unknown they read, by whatever that unknown's own solve is given. It is composed down the tree at each written instance: an unknown that reaches an argument reaches whatever that parameter reaches inside the child. It is precise to a member of a written instance, so that `self.d.w` and `self.d.t` differ. Where a unit of source may make instances through a function value, everything that unit reads counts (the instance plan's rule B, `Unit::may_make_instances`); through a named function the pass reads the function's body, so an inline call and a wrapped one answer alike, as the entry `made-instances/inline-or-wrapped-constructor-same-answer` already requires.
- **What ties unknowns.** The terms of each objective, by the definition of a sum in specification 2.6, looked through the instance's `let`s; and which unknowns can affect each term. One function splits an objective into its terms, and leaf ε₁ uses the same function.
- **Groups.** From the two relations above, with every guard and count taken as "present if": the unknowns of the instance fall into groups, and an unknown whose presence another unknown of its own group can affect is marked, because that kind of problem answers "not built yet" at first (5.12).
- **How each `auto` is written.** Whether it is `auto(free)`: the second output drops that today, and `problem` has nowhere to carry it. A parameter written inside an `auto` (two placements write `auto(seed = ...)`) is carried as data; no search of this plan reads it but leaf φ's.
- **What a written argument reads of another instance's unknown.** For each argument a table writes, and each of the writer's names a braces constraint reads, the unknowns it reads: of the table's own instance, or of an instance below it. The report for a loop needs it (5.8).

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
- **A group of a kind not built**, or one whose objectives are refused (5.7), has no search: its solve answers the failure "not built yet" with the kind, the objectives where that is the reason, and the owning task. A refused objective fails the groups whose unknowns can affect a term of it, and no other. Where no group takes it, because its instance writes no unknown, the planning node declares a solve for it that answers the failure and decides nothing.

An instance with no unknown and no objective runs no planning node, as today (the two assertions of `tests/instance_cost` hold unchanged). The summary reads the planning node of an instance that writes an unknown or an objective, so that a refused objective on an instance with no unknown of its own is counted and not silent.

A solve supposes only the cells of its own group's unknowns. Each reads its decision node, which reads the solve, so each takes the solve's answer, which is the requirement of contract section 6 ("A solve supposes only the places that take its answer"). The test solver as built declares its decision nodes from the solve's own result; whether a decision node declared by the planning node keeps every ring answer the corpus pins can first be seen when a solve runs, and is settled by leaf ε₂ (section 16).

### 5.5 How a solve runs

One body, the same for every search (the code-quality heuristics "clear invariants informatively, redundantly, uniformly enforced" and "single point of truth": the rule that only a trial accepts lives in one place).

1. **Before the first trial.** The body reads its settings (5.10), its instance's `problem`, the cell of each thing it is given (specification 1, "Given"), the guards of its unknowns, and the guards of the links that no unknown of its group can affect. After its first `Cx::suppose` the core refuses a plain read (`Failure::ReadOutsideView`), so everything a ruling says is read "before the first trial" is read here. A failure among these reads blocks the solve. A cycle among them is the solve's own cycle. An unknown whose guard is false is left out; one whose guard is undefined has no decision, with that reason.
2. **Parts.** With the links that are absent left out, the group's present unknowns fall into parts (specification 1). Each part is answered on its own, so one part with no answer does not take another with it.
3. **Search.** The part is handed to the search its unknowns call for (5.6). A search proposes: a candidate it claims is best; or two candidates it claims are equally good; or that no value fits, with what shows it; or that it stopped, with what stopped it and its best point.
4. **Trials.** Every trial supposes every present unknown of the group, because each of their cells reads this solve: the part's unknowns at the candidate, the other parts' unknowns as undefined with a cause that says they are not assigned in this trial. No present link reaches two parts, so that changes nothing a counting constraint of the part shows.
5. **Acceptance.** Every proposed candidate is tried once. One module judges the trial by specification 2.1, with the relations of 5.3. Each constraint that counts is one of five things: absent; satisfied; left out; one that turns the candidate down; or one that shows nothing, because a solve inside answered "none found" or a failure for something it reads. A candidate turned down is never an answer; the search is told and goes on. A trial that shows nothing is neither: unless the answer can be settled without that candidate, the solve answers "none found", or the same failure, and names the inner solve. Where a counting constraint or its guard answers a failure for a cause no unknown of the part can affect, the solve answers the failure "blocked" and names it (decision D10). Where a search stopped with nothing, the body runs one trial at its best point, so that the report's states and causes are the language's own.
6. **The result** gives each unknown of the group its decision or its reason (5.8). Before it answers, the body runs one last trial that supposes every unknown of the group with exactly the content its cell will hold: a decided value, or undefined with its reason. That trial is for the final state to find its work (contract section 6). It is judged only for the parts all of whose unknowns are decided, where it must agree with the part's own accepting trial; a disagreement is a defect, and the solve then answers "none found" for that part and names it.

A body claims its result deterministic when every trial read only deterministic results. Every search starts from points derived from what the body read before its first trial, never from a current or a previous value, so the claim holds wherever trials read only expressions (contract 5.6).

### 5.6 The searches, in the order Leo ruled

Each step is checked against the steps before it. Specification Part 4 says what can be checked exactly and what can only be tested.

**What a search reads under a trial** (leaf ε₁). Two things a search needs are not nodes today. An objective is listed as data and nothing evaluates one; a term of a sum behind a `let` is a piece of another cell's expression. And a verdict is a state: it does not say how far a comparison is from holding, which a real search needs for its cost and the default needs for each inequality's slack. Leaf ε₁ adds both as nodes, so that under a trial the engine evaluates them like anything else:

- the second output gives each term of each objective a unit of its own, the terms being those leaf γ₁'s function gives; the instance declares a cell for each term. A solve reads a term's cell through its trial, in its own instance or, for the second case of specification 2.2, in the instance whose definition wrote the objective. So `post` is minimised by its own term though `total` is undefined (specification 2.6);
- the second output gives each constraint that gives a verdict a second unit, its expression looked through the instance's `let`s down to its comparisons; the instance declares a **measure** node beside the constraint, which answers, for each comparison, the two sides' difference, with the connectives between them. A constraint that is no combination of numeric comparisons has no measure, and a search then has only its state.

The verdict is unchanged: a state with no measured value, as the instance plan's 5.4 has it. Nothing that reads a verdict reads a measure, and a measure is evaluated only when a solve asks for it (decision D9). So during a search through trials nothing but the engine evaluates a design.

**Step 1. The reference** (leaves ε₂, ε₃, ζ). For a part with a finite list of candidates for each unknown, it tries every combination through a trial, keeps those that fit, compares them by specification 2.2 from the measures and the objectives' values under each trial, and answers by 2.3. Nesting needs no code of its own: under a trial the engine works the inner instances out, and their own solves run. It replaces the instance layer's test solver, which is deleted; the runner then loads every entry that lists candidates with the reference. It is exact wherever a part's lists hold every candidate. For a real-valued unknown it answers the listed problem, which is another problem (specification Part 4); the catalogue says of each entry whether its lists prove its answer.

**Step 2. Searches driven through trials** (leaves κ₁, κ₂, λ, μ, ν, ξ). Every step of these searches is a trial.

- *A part's plain formulas as one problem* (κ₁). The existing solvers' pieces for bounds and refutation take one flat problem: unknowns, constraints and dependent cells as expressions over one numbering of cells, and a table of values (`solver/derive.rs::ProblemParts`, which borrows only types of `reify-ir`). On the new engine a constraint is a unit of source whose references are numbered within that unit, each naming a root (the instance, the writer, an element) and steps; which place a reference names is settled by the instance crate's rules for arguments, defaults, braces and collections. So the flat problem is built in the instance crate, as a second public module beside the walk: for a part, it reads the units of the constraints that count and of the cells between them and the unknowns, resolves each reference to its place, renumbers them into one numbering (`CompiledExpr::map_value_refs`), and takes the values read before the first trial. It marks a constraint that reaches the unknowns through anything but plain formulas (an inner solve, a count, a made instance, a member whose kind is not an expression) as not plain, and leaves it out. The module returns types of `reify-ir` only, so the instance crate still does not depend on `reify-constraints`. Leaf κ₁ also makes public in `reify-constraints`, without changing them, the pieces that take such a problem: `solver/derive.rs::derive_domains` and `ProblemParts`, the interval contraction of `hc4.rs`, the residual functions of `solver/residual.rs`, and the types they exchange.
- *Discrete* (κ₂): the reference, with the candidates derived from the problem: both values of a boolean; every variant of an enumeration's type; an integer's range, from the bounds the flat problem gives. An unknown of any type that an `==` pins to a value its part cannot affect has that value as its one candidate. The size of a domain and the number of combinations tried are settings. Within its settings it is exact. An unknown for which no candidates can be derived (an integer bounded on one side; a text or a structure that nothing pins) answers "none found", and says that no search has candidates for it.
- *Real* (λ, μ, ν): a simplex search written as a loop that the solve body drives: the search asks for points, the body evaluates each by a trial, and the search is told the measures and the terms' values. It is new code in `reify-constraints`. Its cost comes from those. Its ranges and starting points come from the flat problem where the part's bounds are plain, and from the range setting otherwise. It answers "no value fits" only where interval arithmetic on the flat problem shows it; otherwise it answers "none found" and names what stopped it. A proposal that an inequality turns down is moved to the nearest point that fits before it is proposed: the existing solver's penalty method lands outside a bound it presses against, by half a micrometre for a length with unit slope, and falls back to its starting point, which is where the 14 mm comes from. λ finds a fitting candidate and the best by a written objective, with an `==` met as closely as possible, and it builds the two cases Leo ruled on 2026-12-13: a value just inside a strict bound, with its note; and "none found", naming the range setting and the missing bound, where the objective runs to the edge of the range. μ adds the default and the verdict on whether an unknown's value is the same in every best candidate, from starting points derived from the problem. ν adds the cost forms of the language specification's 10.8 as specification 2.2 keeps them.
- *Both in one part* (ξ): each combination of the discrete unknowns, with a real search for the rest.

A real search states the tolerance of its decided values (specification Part 3): two values within it are the same value. An entry run with a search compares a real value within that tolerance; an entry run with the reference compares exactly, as today. What shows the tolerance can be reached: for one unknown, a search that brackets the answer goes from the 10 m range to a micrometre in 24 halvings, against a step setting of 1,000; for several unknowns it is tested and not shown, the old engine's own tests assert one part in a million on the same models, and the sweep is the test here. A problem on which the search cannot reach it answers "none found", naming the step setting.

**Step 3. The real search's own arithmetic, as a step of speed** (leaf ο). For a part the flat problem covers whole, the same search evaluates a point by the solver's own arithmetic on the flat problem (`solver/residual.rs`), in a section (`Cx::exclusive`) on a resource the host registers for solver arithmetic, and proposes; one trial accepts. The search, its starting points and its settings are those of step 2, and both evaluate formulas with the same expression evaluator, so the proposals are expected to be the same bits; the signal is that the sweep's table does not change and that trials per solve fall. Measured on 2026-12-08, before #10570 landed: one trial costs 35 to 61 times one evaluation by the numeric solver's own cost function. One resource puts the arithmetic of every plain solve of a session on one thread; that is recorded for task #10551.

**Step 4. One step of power** (leaf τ). The model with a beam that has a `k` at only one `len` (entry `nested-only-fitting-point`: 48 mm and 2 mm): the reference, handed 48 mm, decides it; a search through trials answers "none found" and names the inner constraint that ties the two, which is the "reported at first" Leo ruled. τ lets the outer search use the inner part's flat problem to find a starting point. That is a way of searching and not a second meaning: the answer is still a candidate that a nested trial accepted.

### 5.7 Objectives, and the seam with the objectives design

By Leo's ruling of 2026-12-09 this plan builds three cases and refuses the rest. Leaf ζ builds which objectives a solve is handed, and it is the only leaf that says so.

| | This PRD builds | The objectives design (#11678) owns |
|---|---|---|
| Which terms a part is compared by | the three cases of specification 2.2 | how far an objective reaches; how several from different places combine |
| Refused | objectives from two places on one solve; an objective that reads an unknown it cannot choose; an objective in a sub's braces. The solve answers the failure "not built yet", naming the objectives and task #11678; the rest of the design is worked out | what those cases mean |
| A container's objective, above a child with its own unknown and no objective | the child's own terms or the default, with a note on the child's decision that names the container's objective and task #11678 | whether the child inherits it, as the language specification's 10.5 says |
| Several objectives in one definition | of one sense, added. A `minimize` beside a `maximize` stays the compile error it is today | any other combination |
| The default | the definition proposed in specification 2.2, behind one function | its definition; whether it settles a tie a written objective leaves |
| `auto(free)` | takes one best candidate and warns | what else it means |
| A `Money` objective's margin, `cost_robustness_tradeoff` | as specification 2.2 keeps them (leaf ν) | any change |

An objective that presses on a strict bound, and one that runs to a side no constraint bounds, were ruled on 2026-12-13 and are built by leaf λ (specification 2.3).

Two tracked examples are refused until the objectives design rules (`examples/whole_model_cost_min.ri`, `examples/whole_model_joint_drive.ri`: a container's objective over a child's own unknown). Three more tracked sources change an answer under the row on a container's objective, with the note (`examples/objective_inheritance.ri`, `crates/reify-cli/tests/fixtures/explain_inherited.ri`, `tests/prd-gate/fixtures/objective_inherit_ambiguous.ri`). Leo was told on 2026-12-09: "Three examples do not run on the new engine until that design is done." Refusing the child's solve instead would change an answer he was shown: on the model where `Asm` writes `minimize u` above a `Beam` with its own `k`, 60 mm and 40 mm.

### 5.8 The reasons a solve may give, and the reports

The list is closed and is fixed here. Leaf β builds it as one type in the instance crate's seam, because the unknown's cell, the summary and the host's answers name it; leaf ε₂ gives the reasons; leaf η carries each to the unknown, the summary and the report. A leaf that needs another reason adds it to this section and to the type in the same change.

| An unknown's decision | Carries | Class |
|---|---|---|
| decided | the value; which case of 5.7 gave its terms (its own definition's objective, a definition's objective for its parameter, the default, or none where an `==` pinned it); a note where the value sits just inside a strict bound, or where a container's objective was not applied; a warning where `auto(free)` took one of several | |
| no value fits | each constraint that turned a candidate down, with its verdict at the trial of the best point; where the cause is an inner solve that decided nothing, that solve and its reason | other |
| not unique | two best candidates that differ in this unknown | other |
| none found | what stopped the search: a setting and its value; or the edge of the range setting, with the bound that is missing; or that no search has candidates for an unknown of this type. The best point, and the verdicts at its trial | other |
| presence undetermined | the guard and its cause | the cause's own |

The class is the instance layer's (`cause.rs::Class`): "partial" marks what is undetermined only because a root's parameter has no value or an argument is an explicit `undef`, which the flag for a deliberately partial design allows; "other" fails `check` with or without the flag. A constraint that is left out is undetermined with its own cause's class, as today.

| A solve's failure | When |
|---|---|
| cycle | the solve is on a ring (contract 7.7) |
| blocked | something it must read before its first trial failed; or a constraint that counts, or its guard, answers a failure for a cause no unknown of the part can affect (decision D10) |
| not built yet | a kind of problem this plan has not built, or objectives it refuses: with the kind, the objectives where that is the reason, and the owning task's number |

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
| the cost margin | 2 percent, at least 1e-9 in SI | `solver/floor.rs` |

The range is where a search looks, and never an answer: an objective that runs to its edge, on a side no constraint bounds, answers "none found" (Leo, 2026-12-13). The same for the default is proposed (specification 2.3). What is arithmetic and not a setting (the tolerance at which a search calls itself converged) is covered by the kind's version. What is language meaning (the tolerance of `==`, `reify_core::scalar_tolerance`) is neither. Where a setting is written by a user is the session layer's.

### 5.11 The corpus

The catalogue lands with this PRD and is frozen when leaf α turns it into files, as the instance plan's was. Leaf α also:

- adds the words of this PRD to the runner's vocabulary of needs, each owned by one leaf (section 12.2 names each leaf's word), and retires `solve-real`, whose owner, task #10610, closes when this PRD is decomposed. The eleven entries that carry it are re-tagged with the words they need;
- gives the eight existing entries with open rows the answers the rulings give (the catalogue's last part lists each row; a row no ruling answers stays open and is listed for Leo at gate θ₁);
- adds the forms an expectation needs: an unknown's decision and what it carries (5.8); a failure by code with the task it names; which constraints count for an unknown and what ties unknowns, read from `problem`; which unknowns can affect a place where a gap starts; a verdict's measure; an instance's groups; a setting; a real value within the tolerance a search states; one of a set of values;
- lets an entry pin one answer for the reference and another for the searches only where the catalogue says so, and only as "none found" against one of the three answers (specification Part 3).

An entry that lists candidates is run with the reference. An entry is also run with the searches when it needs a search's word, with its candidates ignored. From leaf κ₂ on, the runner compares the two on every entry whose unknowns are all discrete and whose lists the catalogue marks as holding every candidate, in both orders of request. The one entry that pins "none found" for the searches and a value for the reference says so from the start, with the word of the leaf that removes the difference (`nested-point`, leaf τ), so no leaf edits an expected answer. Property tests over generated small models do the same in every order of candidates, as the model checks of 2026-12-01 did. The two-places run and the edited-session run of the instance plan apply to every entry unchanged.

**As built (α, #11834).** The keys are the ones `tests/corpus_runner/entry.rs`, `expectation.rs`, `decision_form.rs`, `relation_forms.rs` and `solve_settings.rs` accept. An unknown word, form, decision word, note kind, warning or setting fails the load, naming it. Section 15, point 1, is decided as follows. A decision is the row form `decision = { word, ... }`. `word` is `decided`, `no-value-fits`, `not-unique`, `none-found` or `presence-undetermined`, or a list of them where any one may answer (`["decided", "none-found"]`). A decided value is at most one of `value`, `one_of = [...]`, `range = { above | at_least, below | at_most }` and `near = { value, within }`, and only beside `decided`. What a decision carries is a key allowed only beside the word that carries it:
- with `decided`: `terms` (`own-objective`, `parameter-objective`, `default` or `pinned`: the case of specification 2.2 that gave them), `notes = [{ kind, objective?, task? }]` with the kinds `strict-bound`, `container-objective-not-applied` and `robustness-floor-applied`, and `warnings = ["free-took-one"]`;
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
- `differs_from = { path, by_more_than }` and `near_path = { path, within }`, how two answers stand;
- `not_failed = {}`;
- `duty = { away_from_edge = "agree-within-declared-tolerance" }` or `{ at_edge = [words] }`, what a solve over a result that is not deterministic owes.

Each row may also carry:
- `run = "searches"`;
- `nested_point = "built" | "unbuilt"`, and `"unbuilt"` only on a `none-found` decision;
- `settings`, the settings the row is asked under;
- `tolerance = { of, times }`, a real value compared within `times` the tolerance the search states for the unknown at `of`, which requires `real-search`;
- `as_written`, the catalogue's cell verbatim where the form says less.

An entry may also carry `options_not_picked`, and `candidates_line = { holds, text, roots_yes? }`, where `holds` is `yes`, `partly`, `no-real-valued` or `no-other-reason` and `roots_yes` goes only with `partly`. `[settings]` holds `path_depth` beside the keys of 5.10: `real_search_steps`, `discrete_combinations`, `integer_domain_values` and `mixed_discrete_combinations` (counts), `real_range = { length | angle | other = { low, high } }` and `cost_margin = { fraction, floor }`. One closed list of those keys is read by `[settings]`, by a row's `settings` and by `stopped_by`, so leaf ι's table names each setting by these keys. The answer notation gains a rational magnitude (`200/3 mm`, which the catalogue states exactly) and a text value, quoted inside the notation (`value = '"acme"'`).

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
- `differs_from` and `near_path`: `cost-forms`, compared by ν.

A failure requires one word for each part it pins, so a failure naming objectives and a task requires both `objective` and `groups`.

A word built at or after the reference is `reference` itself or a word whose leaf follows ε₂ in 12.3: `objective`, `solve-report`, `settings`, the six search words and `result-in-solve`. The vocabulary's one table marks each `at_or_after_reference`. γ₁, γ₂, ε₁ and δ precede ε₂, so `counts`, `gap-origins`, `measure` and `groups` are built before `reference`. An entry needing only those and the instance plan's words would be ready before ε₂, and would fail naming it. A decision that carries a key already requires `solve-report`, one of these words. When α added the rule, the corpus held no entry pinning a decision without such a word.

One form requires no word: a bare `not-built-yet`, answered by β, which owns no word.

Which forms are compared yet is a separate match in `answer_check::mismatch`, with one arm per form of this plan. Until its leaf writes the comparison, each arm answers with a mismatch naming that leaf (`not_compared_yet`), never a skip. A leaf that writes a form's comparison replaces that form's arm with it, in the change that builds the answer. It leaves `Form::required_words` as it is: the words an entry needs for the form do not change once the form is compared.

The two runs are two files of `tests/corpus_runner/`. `row_placement.rs` reads an entry's needs and rows alone: which runs the entry has, which rows each compares, and how. `runs.rs` holds when each run is ready over `built.toml`, and replaces the one readiness rule. The loader's check that a row is compared in some run reads only `row_placement.rs`, so no module cycle runs through the entry's load rules.
- **Which runs.** An entry that lists candidates has a run with the reference. An entry that needs a search's word has a run with the searches, its candidates ignored. The search words are `discrete-search`, `real-search`, `default-search`, `cost-forms`, `mixed-search` and `nested-point`, marked in the vocabulary's one table. An entry with neither has a single run.
- **When each is ready.** The reference waits for every word but a search's, the searches for every word but `nested-point`, and the single run for every word. A disputed entry has no run.
- **Which rows each compares.** The reference compares a row only when the row's root lists candidates and the row is marked neither for the searches nor `"unbuilt"`. The run with the searches compares a `"built"` row only once `nested-point` is built, and an `"unbuilt"` row only until then. The single run compares every row not marked for the searches. A row compared in no run fails the load.
- **Entry-level rows.** The compile and roots rows belong to the entry and are checked once when any run is ready: in the reference where the entry has one, else in its one run. The run with the searches waits for every word the reference waits for, so it is never ready alone on an entry that has a reference.
- **Values with the searches.** A value in the run with the searches is compared exactly, as in the reference, unless the entry needs a search that states a tolerance (every search word but `discrete-search`, marked `tolerance` in the vocabulary's one table) and the row pins a number: a number, a list or structure holding one, a decided `value` or `one_of` holding one, or any `range` or `near` (`row_placement::comparison`). Such a row is compared within the tolerance by λ, which compares an integer answer exactly, and is a mismatch naming λ until λ writes the comparison.
- **Waiting counts.** `waiting.toml` keeps its formula, an entry counted under every owner of an unbuilt word. Where the reference is ready, the unbuilt words are the search words, so this is the rule's count.
- **Whole-corpus scenarios.** Scenarios C1, C2, C3 and C6 compile every entry, ready or not, and leave out a disputed entry (`bookkeeping::scenario_entries`).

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

### 5.12 The scope by the switch, row by row

The table Leo was shown on 2026-12-12, with the counts taken again on 2026-12-13 over the 1,316 tracked `.ri` files outside the corpus (212 written `auto`s in 131 files), and four rows the first table did not have.

| Kind of problem | In tracked sources outside the corpus | Built by |
|---|---|---|
| Real-valued unknowns of one owner, with the undisputed objectives | 133 `auto`s | λ, μ, ν |
| The same, where an objective presses on a strict bound | 17 of the 32 files with an `auto` and an objective write a strict inequality; eight were read and are of this kind | λ: a value just inside the bound |
| The same, where an objective runs to a side no constraint bounds | at least two test fixtures | λ: "none found", naming the range setting. These change from a value today to no value, and go on the list of sources to change at the switch |
| Boolean, integer and enumeration unknowns | 25 (22 boolean, 2 integer, 1 enumeration) | κ₂ |
| Discrete and real unknowns in one part | 2 fixtures | ξ; one of the two also needs ν |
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
| `auto(free)` | 49 uses | γ₁ carries the mark; ζ gives the answer |
| Type arguments written `auto` | 15 | not this plan |
| The disputed objective cases | 2 examples refused; 3 sources changed, with a note | #11678 |

The rows of written `auto`s add to 212: 133, 25, 13, 23, 15 and 3. Leaf ρ's sweep is the check on this table: it finds what the counts cannot, such as a tracked solve that needs something no row names.

### 5.13 What changes in the documents

Two leaves make the changes below. **χ₁** lands at once and makes the changes that restate a ruling. **χ₂** follows gate θ₁ and makes the ones marked "after θ₁", which carry a statement the specification still marks PROPOSED, in the words Leo rules there. The wording of χ₁'s rows is fixed here so that Leo approves it with this PRD; the leaf does not escalate unless it must depart from it. Each change to Part A of the contract is recorded as the contract's amendment log requires: a marker at the changed text, a bullet in Part C, and a row in the log.

**Contract section 8.**

| Where | Now | After |
|---|---|---|
| One solve per coupled group, second paragraph | "key the node "by solve unit, which is one template scope OR a merged cross-scope cluster, never by scope alone"" and what follows on a cluster re-forming | a sentence after it: "Since Leo's ruling of 2026-12-12 a group lies within one owner, so no cluster crosses scopes; a group is named by its first unknown." |
| How a solve runs, second bullet | "Before that it reads declarations, source, and what its instance is given from outside: its arguments." | "Before that it reads declarations, source, and what it is given from outside its instance: the arguments, and the names of the writer of its braces, that its constraints can read. What it is given that depends on its own answer is a cycle, and is reported." After θ₁: whether what its objective can read is given too. |
| How a solve runs, third bullet | "Its **result** is a map from each unknown to its value." | "Its **result** gives each unknown it owns a decision: its value, or the reason it has none." |
| How a solve runs, fifth bullet | "**A failed solve** is a stored result. Each unknown it owned is then undetermined, with that cause." | "**A solve that decides nothing for an unknown** still answers a value: that unknown is undefined, with the solve's reason. One part of a solve's unknowns with no answer does not take the others with it." The two sentences that follow it stay. |
| Who decides an unknown, "Written in a definition" | "it is decided inside each instance of that definition, by the constraints inside that instance" | "it is decided inside each instance of that definition, by the constraints inside that instance that the source lets it affect" |
| Who decides an unknown, "Written at the use site" | "Every constraint inside that instance whose verdict depends on the result, through any chain of reads, bears on it." | "Every constraint inside that instance that the source lets the unknown affect counts for it: its expression, whether it exists, or another unknown it reads. It is decided from the source, before anything runs." |
| Who decides an unknown, "What counts as inside an instance" | "An instance that an argument's expression makes is not inside the instance that receives the argument", with "Leo ruled so on 2026-12-01 (Part C)." | the sentence stays, and after it: "The same holds for an instance that a `let` or a constraint written in a sub's braces makes: it is the writer's, by where its text is. Leo ruled so on 2026-12-09 (Part C)." |
| How groups are formed, first rule | "the solve reads the guard through its view and leaves out what is absent" | "the solve leaves out what is absent, and answers each part that is then independent on its own". After θ₁: which guards it reads before its first trial. |
| How groups are formed, third rule | "**Groups whose problems depend on each other's unknowns are one group.** If the plan misses that, and working each out then needs the other's answer, the two are a loop" | "**Unknowns of different owners are never one group.** Each instance decides its own unknowns from what it is given, and a group lies within one owner. Where two solves each need the other's answer before either can try anything, the two are a loop" The rest of the paragraph stays. |
| What the contract does not decide | the heading, its introduction and six items | "**What the contract left to the solve design, and where each now stands.** How an objective reaches unknowns it was not written beside, and what governs a group that spans a child with an objective of its own: three cases are built and the rest is the objectives design's (task #11678). A recursion: no special rule; a level is an instance like any other. A group's size: no limit, and never a simplified problem; what bounds a solve is its solver's settings. A constraint whose guard reads an unknown: present or absent in each trial, and judged by the trial. An unknown inside structure that another unknown of the same group controls: the failure "not built yet", until Leo decides the next steps of solving power." |
| What the kept solvers lack | the paragraph | "**What the kept solvers lacked for this** is built by `docs/prds/solve-on-the-core.md`: searches driven through trials that start from points derived from the problem, hand back their best point, and try integers for a count. One problem that mixes pose and real unknowns answers "not built yet"." |

**Contract section 9.** "a failure, with a structured description: a kernel error, a failed solve, a body's own limit;" becomes "a failure, with a structured description: a kernel error, a body's own limit;" with the sentence after the list: "A solve that decides nothing is not a failure (section 8)."

**Contract Part B, Example 11.** "decided once, at that call, by everything inside the creator that reads the result" becomes "decided once, at that call, by every constraint inside the creator that the source lets it affect".

**Contract Part C and Part E.** A bullet under "Also ruled in discussion" for the rulings of 2026-12-08 to 2026-12-13, pointing at the specification's Part 6 and not restating it. The bullet "The solve design" under "Left to later designs" is replaced by what is left: the objectives design, the next steps of solving power, and a solve's way of saying it meets the tighter rule of determinism. In Part E the row "Coupled scopes" reads "Never one problem; an unknown written at the use site is how a writer has two chosen together".

**Language specification.**

| Section | Change |
|---|---|
| 2.9, strict `auto` | "If the system cannot determine a unique best resolution, strict `auto` is an error." becomes "If several values are equally good, a strict `auto` has no value, and two of them are reported." |
| 2.9, the second of the two more placements | the reason "The `auto` would be in the parent's text while the member is the sub's, so it would have no single owner." is removed for the constructor argument; the sentence says the placement is not accepted yet |
| 8.9, resolution order | "Resolution does not cross recursive instance boundaries." is deleted. "Each instance resolves its own `auto` parameters independently." stays |
| 8.9, the three categories | 1: a candidate that violates a constraint that counts is turned down, and a constraint the unknown cannot affect is checked against the result and reported. 2: "Resolution failure. Propagates as indeterminate" becomes "the unknown has no value, with the constraints that stopped it named". 3 keeps its sentence and gains: "A candidate whose trial runs into the limit on the depth of a path is turned down." |
| 9.3, strict | "If not, resolution failure with diagnostic." becomes "If not, the unknown has no value and the report says why." |
| 9.3, which commands resolve | after the sentence on a strict `auto` bounded on one side: "An objective that presses on a strict bound gives a value just inside it. An objective that runs to a side no constraint bounds gives no value." |
| 9.3, tiebreaking rule | deleted for a plain `auto`; for `auto(free)` it says that one of the equally good values is taken and a warning says so |
| 10.5 | after θ₁, a note: on the new engine a child with its own unknown and no objective takes the default, and its decision says that the container's objective was not applied; an objective written in a sub's braces, as in this section's example, is refused; both are the objectives design's to settle |
| 10.6 | step 2, "Treat resolved leaf scopes as fixed.", becomes "An inner instance decides its own unknowns from what it is given, afresh under each value an outer instance tries." "Bottom-up is an approximation when scopes are coupled." becomes "That nesting is the meaning, not an approximation." |
| 10.8, subtree and whole-model cost | a note that on the new engine a parent's objective over a child's own unknown is refused until the objectives design rules, and that the fixed cap on a merged problem has no successor: nothing is simplified |

Section 10.7 is the objectives design's and is not changed here. The rows for 9.3's two sentences on an objective at a bound, and for 2.9 and 9.3 on `auto(free)`, restate rulings and are χ₁'s. By the instance plan's decision D5, which Leo ruled, the language specification is amended ahead of the switch, and until the switch it describes in these places an engine that is not the one running.

**Instance plan, section 5.6.** Items 3, 8 and 9 are restated as the rulings have them, and the tag "real" is replaced by this PRD's words. Its section 5.4 gains a sentence: how far a constraint is from holding is a node beside the constraint, which this PRD adds, and the verdict stays as that section has it.

## 6. When a test contradicts a ruling, and how the text is settled

"Escalates" means the task raises an escalation to Leo through the orchestrator. In every route the leaf goes on with the rest of its work.

- **A ruling of Leo's** (specification Part 6, and every statement of Parts 1 and 2 marked ruled or ruled as shown). A leaf never changes one and never weakens a test to fit the code. If the work shows one cannot stand, the leaf puts the model on the list of disputed entries, escalates with the evidence and the question, and proposes no rewrite.
- **A PROPOSED statement of the specification.** A leaf builds it as written. If the model it is tested on cannot pass, or two entries cannot both pass, the entries go on the disputed list and the leaf escalates. It does not choose.
- **An expected answer in the catalogue** that is marked as following from a ruling but was not shown to Leo, or as resting on a proposal. The answers were traced by hand. A leaf that believes one is wrong does not edit it: it disputes it, with the answer the catalogue gives, the answer it believes right, and the sentence of the specification each rests on.
- **This PRD's own mechanism** (sections 5.1 to 5.6: what a node is called, how the pass is computed, what the walk returns, how a search steps). It is a starting form. A leaf may build it differently, provided every entry and every scenario of section 10 passes with its expected answers unchanged and nothing in the contract or the specification is broken. It records what it built in section 5 in the same change. It does not escalate for this.
- **The contract.** A change beyond the wording of 5.13 is written on the leaf's branch and is not merged until Leo approves, as the core plan's section 6 says.

## 7. Decisions

Each is stated with what it costs. **Leo approved the plan on 2026-12-13.** D3, D4, D8, D10 and D11 are rulings he gave on questions of their own; the others he approved with the plan.

### D1. On what basis the consumer gate is passed

Section 4. *Recommended:* the basis Leo ruled for the core plan and the instance plan: the corpus is the consumer inside this PRD, and each leaf's signal is named entries passing in the merge gate. Added here: the sweep over the tracked sources, whose table a gate test holds. *Cost:* until the switch a user cannot run a design on the new kinds, and a fault that only a surface shows is found later. *Alternative:* a developer command that prints the new engine's answers for a file. The instance plan recommended it as the first thing the session-layer PRD builds, and it stays there.

### D2. Where things live

Section 5.1. *Recommended:* a new crate for the kinds and for choosing; the walk under a trial promoted to a public module of the instance crate; the pass in `reify-eval-source`; the stepped search in `reify-constraints`; the runner where it is, with a dev-dependency. *Why:* the instance kinds should not link a solver library, and which solver searches is a different thing to vary from what an instance is (the heuristics "well-defined purpose for each entity" and "carefully factored orthogonal dimensions of variability"). The walk is one deep function family with a narrow face (the heuristic "deep modules with appropriate nesting and coherent narrow interfaces"). *Cost:* the instance crate's public face grows by the walk, the types of `problem`, `Decision` and the reasons, and registration; the reasons are then enumerated in the instance crate, where today it enumerates none. *Alternative:* the kinds inside `reify-eval-instances`. Nothing is made public; the crate then depends on `reify-constraints` and on the system library it links, and holds two responsibilities.

### D3. Searches through trials first (ruled)

Leo, 2026-12-13: "Through trials first (Recommended)". Section 5.6. It changes the order of work under his pick of 2026-12-12 ("Propose, then accept") and nothing else: a trial still accepts every answer, and the real search still gains its own arithmetic. What it costs, as put to him: about 0.2 s for a first solve over ten formulas; the simplex loop and the objective forms written again; about fifty open tasks improving loops that only the old engine will call.

### D4. The existing solvers' loops are not hosted (ruled)

Part of the same ruling, whose words name the numeric and the discrete solvers. The discrete search is enumeration through trials; `CpSatSolver` and `mixed_solve` are not called. *Trigger for a faster discrete path:* the cost report of leaf σ showing discrete parts as a large share of solve work. *The pose solver is hosted* (leaf φ): it works on realized data, waits on no read, and proposes a pose that a trial accepts. Whether that stands is the geometry and compute design's.

### D5. A refused objective is the failure "not built yet"

Sections 5.7 and 5.8. *Recommended:* the solve answers the failure "not built yet", naming the objectives and task #11678; everything else in the design is worked out. It keeps the list of three failures Leo ruled on 2026-12-09. *Why not a compile error:* the instance plan's decision D5 keeps every tracked file compiling until the switch, and the objectives design will give these cases a meaning.

### D6. "Everything a solve is given" is read as the instance plan has it

Leo's ruling of 2026-12-08 says "Everything a sub's solve is given, arguments and the writer's names alike, is read before its first trial." The instance plan's section 5.6, item 6, which he approved on 2026-11-26, says a solve reads only the arguments its constraints read, and its scenario S10 pins it: `sub b : Plate { note = self.b.area / 40mm }` is no cycle when no constraint of `Plate` reads `note`. *Decided here:* the ruling is about when a thing is read, and item 6 about which things. If that is wrong, the `note` model becomes a cycle.

### D7. The documentation rule: the same exception

The project's rule is that a PRD which changes what a `.ri` author can observe carries the documentation chunks, a worked example, the cheatsheet's index line and a check that an author can find the feature. Leo granted the instance plan an exception (its decision D6) because until the switch the running tool does none of this. *Recommended:* the same here, with the obligation written onto task #10551 when this PRD is decomposed: the `solving` chunk, the meaning of "no value" and "not unique", a value just inside a strict bound, the report for a loop, the settings.

### D8. A container's objective above a child with its own unknown (ruled)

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
5. An unknown that is the whole value of a child's parameter takes that definition's objective whether it is written `auto` in place or named by a `let` first (specification 2.2 and Part 5, point 13).
6. An unknown of a type for which no candidates can be derived answers "none found", a value with a reason, and not a failure: a tracked fixture tests `determined` on such an unknown today.
7. The tolerance of a decided real value is the kind's own, as specification Part 3 proposes it, and not a setting.
8. A constraint that calls `distance` or `parallel` over real-valued unknowns is an ordinary constraint over formulas and goes to the real search. No tracked source with an `auto` reaches the old engine's SolveSpace route today.
9. The language specification and the contract are amended in two steps (5.13): what restates a ruling now, what the specification still proposes after Leo has ruled it.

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

## 9. Seams with other work

| Neighbour | Direction | What crosses the seam | Owner | State |
|---|---|---|---|---|
| The instance plan (`docs/prds/instances-on-the-core.md`) | consumes, and widens | `problem`; `Decision` and the reasons; the kind of `solves` and its bindings; the unknown's cell; the verdict and its measure; the walk under a trial; the summary; the corpus and its runner | The instance crate owns the types, the walk and the flat problem. This PRD's leaves α, β, γ₁, γ₂, ε₁, δ (the summary reads the planning node), ε₃, η and κ₁ edit that crate, and record what changed in that plan's section 5.6. Its leaf θ₂ (#10648, in progress) edits the same crate: a leaf of this PRD rebases on it | its 5.6 is built |
| The core (`docs/prds/evaluation-core.md`) | consumes | views, a view inside a view, sections and resources, cancelling, snapshot inputs | the core plan. This PRD changes nothing in `reify-eval-core` | built, but `Cx::progress` (#10574) |
| The objectives design (task #11678) | hands to | section 5.7's table | as the table says | its milestone depends on #10610 and reaches Leo when this PRD is decomposed |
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
| H2 | A kind of problem not built is loud | each kind of 5.12 that answers "not built yet", and each refusal of 5.7, one on an instance with no unknown among them | a failure at a solve that names the kind, the objectives where that is the reason, and its owning task; the rest of the design is answered; the summary counts it | δ, and ζ for the refusals |
| H3 | Progress reaches a request | a long search | events at the solve's path, for every live request that needs it | π₂ |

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
| #7632, #7643 (both behind the follow-up holder #10376) | two defects of the old floored solve: it answers "infeasible" for a region that is feasible, and searches for a point it then discards | leave both. #7632's measured case is a catalogue entry for leaf ν, which must answer "none found" with its best point where it cannot show there is no value |
| #6554 | the discrete solver does not demote a strict `auto` that is not unique | leave. It is an interim fix for the old engine, blocked at its merge since 2026-12-13. On the new engine leaf κ₂ gives the ruled answer |

- **Priority:** decision D12.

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

Thirty leaves. Each leaf's task id follows its label.

### 12.1 Rules that hold for every leaf

1. **The corpus is the acceptance.** A leaf's signal is that the entries which need its word, and no word of a leaf that is not built, run and pass, in both orders of request, with the reference and, where the entry needs a search, with the searches. It adds its word to the runner's list in the same change.
2. **Never an approximation.** A kind of problem that is not built answers the failure "not built yet" with its owner. A search that cannot show an answer says "none found". Nothing is simplified, defaulted or taken from a current value.
3. **Section 6 applies.** A leaf never edits an expected answer or a ruling. A disputed entry goes on the list.
4. **The old engine's answers do not change.** No file on the held list is edited. A change inside `reify-constraints` adds, or makes public; it does not change what an entry point the old engine calls computes. The workspace's tests pass with no expectation edited.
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

- **β (#11835). The seam is public, and the crate exists.** Section 5.1, the items marked β: the walk under a trial as a public module that reads every verdict it is asked for, with the test solver built on it; a trial that can suppose an undefined cell; what a body reads before its first trial; `Decision`, the reasons of 5.8 and the data a planning node, a solve and a report node answer, with the host's answers for them; a setter for the kind of `solves`; registration of kinds and of a resource on the host. Registers `reify-eval-solve`, with one kind at `solves` that answers the failure "not built yet", and the runner's dev-dependency.
  *Edits:* root `Cargo.toml`, `Cargo.lock`, `scripts/crate-strata.json`.
  *Signal:* scenarios I1 and I6; a scenario test on a host with the solve crate's kind reads the failure "not built yet" at an unknown.
  *Prereqs:* α.

**Phase 1. What the source says, and the reference.**

- **γ₁ (#11836). What an unknown can affect.** Section 5.3: counts; the terms of an objective and what ties unknowns; groups; how each `auto` is written; what a written argument reads of another instance's unknown. `problem` carries each. Word: `counts`.
  *Signal:* the `problem` rows of the entries that need `counts` pass: for each unknown, the constraints that count, the terms that tie, its group, and whether it is free; both forms of each pair of the catalogue's first part list the same.
  *Prereqs:* β.

- **γ₂ (#11837). Where a gap can start, and following a cause.** Section 5.3. The walk is driven by the relation and follows a cause through the trial. Word: `gap-origins`.
  *Signal:* the rows that say which unknowns can affect a place pass; scenario test: on the `Bracket` with `let stress`, the walk under a trial gives the stress constraint's gap at `load`, and the same for the inline form.
  *Prereqs:* γ₁.

- **ε₁ (#11838). What a search reads under a trial.** Section 5.6: a unit and a cell for each term of an objective; a second unit and a measure node for each constraint. Word: `measure`.
  *Signal:* the measure rows and the term rows of the entries that need `measure` pass; scenarios I7 and I8.
  *Prereqs:* γ₁.

- **δ (#11839). The planning node.** Section 5.4. `solves` reads `problem`, answers the groups, and declares the solves, the decision nodes and the report nodes. A group of a kind 5.12 says is not built answers the failure "not built yet" with the kind and the decision task's number. Every other solve still answers "not built yet", owned by leaf ε₂. The summary reads the planning node of an instance that writes an unknown or an objective. Word: `groups`.
  *Signal:* the entries that need `groups` and no later word pass their group rows; scenarios I2 and H2.
  *Prereqs:* γ₁.

- **ε₂ (#11840). The reference: trials, fitting, and an answer for each unknown.** Sections 5.5 and 5.6 step 1: the body of a solve, laid out as rule 7 says; what is read before the first trial; parts; trials; the acceptance module, with its five outcomes; the search over listed candidates in every combination; the answers of specification 2.3 with no objective and no default, so that among fitting candidates only the closeness of an `==` chooses; the last trial. The runner loads an entry that needs a word of this PRD with the reference. Word: `reference`.
  *Signal:* the entries that need `reference` and no later word pass; scenarios I3, I5, I9, K1, K4, K7, K8 and V1. If K8 fails, the leaf builds the other layout of section 16 and records it in 5.4.
  *Prereqs:* γ₂, ε₁, δ.

- **ε₃ (#11841). The runner uses the reference everywhere, and the test solver goes.** Every entry that needed `solve-forced`, `solve-infeasible` or `nested-solve` is run with the reference: every combination of its candidates in place of the test solver's tuples. `src/test_solver/` and the feature `test-solver` are deleted.
  *Signal:* each of those entries passes with its answers unchanged, or is on the disputed list with its escalation; `git grep test_solver` finds nothing in the crate.
  *Prereqs:* ε₂.

- **ζ (#11842). Which terms a part is compared by, and which candidate is better.** Section 5.7 and specification 2.2, 2.3: the three cases; the refusals, and the solve of a refused objective that no group takes; objectives of one sense added; a part compared by its own terms; the default behind one function; `auto(free)`; the note for a container's objective. The reference compares from the terms' cells and the measures under each trial. Word: `objective`.
  *Signal:* the entries that need `objective` and no later word pass, the refusals among them by their failure and the objectives it names; scenario H2 for the refusals.
  *Prereqs:* ε₂.

- **η (#11843). Every reason reaches the unknown, the summary and the report.** Section 5.8, the report for a loop included. Word: `solve-report`.
  *Signal:* scenarios I4, K3, K7 and H1; the entries that need `solve-report` and no later word pass their decision rows with what each carries.
  *Prereqs:* ε₃, ζ.

- **θ₁ (#11844). Leo rules Parts 1 and 2 of the specification.** DO NOT IMPLEMENT. A gate that escalates to Leo when it dispatches, with: Parts 1 and 2; every entry that was disputed and how it was settled, and any still disputed; the entries marked as resting on a proposal, each with what the reference gives; the points of Part 5 that the reference tests; the open rows the catalogue lists for him. Since 2026-12-13 it also waits on the verification gate #11881 (section 11) and brings what that check found. The session that takes the escalation writes his rulings into the specification, changes its status line for those parts, and files what the rulings change as tasks.
  *Signal:* the specification's status line names his ruling of Parts 1 and 2 and its date.
  *Prereqs:* ε₃, ζ, η.

**Phase 2. Searches through trials.**

- **ι (#11845). Settings.** Section 5.10: the one table; a snapshot input per setting; the decision "none found" naming a setting. Word: `settings`.
  *Signal:* scenario V5 on the reference's own limit, the number of combinations it tries.
  *Prereqs:* ε₂.

- **κ₁ (#11846). A part's plain formulas as one problem.** Section 5.6: the second public module of the instance crate; the pieces of `reify-constraints` made public.
  *Signal:* scenario V6, on every part of the corpus the module calls plain; a part with a count, an inner solve or a made instance between an unknown and a constraint is marked not plain.
  *Prereqs:* γ₁, ε₁.

- **κ₂ (#11847). The discrete search.** Section 5.6. From this leaf on the runner compares the searches with the reference on every entry whose unknowns are all discrete and whose lists hold every candidate, and a property test does the same over generated models in every order. Word: `discrete-search`.
  *Signal:* the entries that need `discrete-search` and no later word pass with no candidates listed, a count that is an unknown among them.
  *Prereqs:* κ₁, ζ, ι.

- **λ (#11848). The real search: a candidate that fits, and the best by a written objective.** Section 5.6. Word: `real-search`.
  *Signal:* the entries that need `real-search` and no later word pass with no candidates listed, each real value within the tolerance the search states, nested ones among them; the entries for a strict bound and for a side with no bound pass; scenarios V2 and V3; the entry `nested-only-fitting-point` answers "none found" and names `len + k == 50mm`.
  *Prereqs:* κ₁, ζ, ι; since 2026-12-14 also the verification gate #12000 (section 11.1).

- **μ (#11849). The default, and whether a real unknown has one best value.** The default over the inequalities that count, largest smallest slack first; the verdict, unknown by unknown, from a second search started from other points derived from the problem; two candidates shown, each tried. Word: `default-search`.
  *Signal:* the entries that need `default-search` and no later word pass; one problem solved from two derived sets of starting points gives one class of answer.
  *Prereqs:* λ.

- **ν (#11850). The cost forms of the language specification's 10.8.** A `Money` objective's margin and `cost_robustness_tradeoff`, as specification 2.2 keeps them, in the stepped search. Where it cannot be shown that no candidate meets the margin, the answer is "none found", with the best point. Word: `cost-forms`.
  *Signal:* the entries that need `cost-forms` and no later word pass.
  *Prereqs:* λ.

- **ξ (#11851). Discrete and real unknowns in one part.** Word: `mixed-search`.
  *Signal:* the entries that need `mixed-search` pass, the two tracked fixtures' models among them.
  *Prereqs:* κ₂, μ, ν.

- **π₁ (#11852). Cancelling.** Section 5.9.
  *Signal:* scenario K5.
  *Prereqs:* λ.

**Phase 3. The scope by the switch.**

- **ρ (#11853). The sweep: every tracked solve gets an answer.** INTEGRATION GATE. A test that compiles every tracked `.ri` source outside the corpus that writes an `auto` through the second output, loads it on a host with the solve kinds, and asks for every unknown's decision. It commits a table and `docs/notes/solve-sweep-report.md`. Each unknown is in exactly one class: decided; no value fits; not unique; none found, with what stopped the search; "not built yet", with the kind or the objectives and the owner; or blocked, with what blocks it and the task that owns that (a geometry member, #10611; a member at or below an else branch, #10648; a port body's constraint, #11763). A gate test fails when an unknown's class differs from the table. The report lists the sources whose answer changes at the switch by a ruling, and the counter totals of the run.
  *Signal:* the committed table. The leaf escalates with the list of unknowns that answer "none found" by a setting's limit, and of any it cannot put in a class.
  *Prereqs:* ε₃, η, ξ.

- **σ (#11854). What solves cost.** The core's counters on the nested models of the catalogue and on the sweep: body runs of solves, trials, store lookups, fresh and after an unrelated edit, and the share of discrete parts. Written to `docs/notes/solve-cost-report.md`. Times are reported and never asserted.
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

- **θ₂ (#11858). Leo rules Parts 3 and 4 of the specification.** DO NOT IMPLEMENT. A gate that escalates to Leo when it dispatches, with: Parts 3 and 4; the rest of Part 5; what leaves κ₁ to τ disputed; the sweep's table and the cost report.
  *Signal:* the specification's status line names his ruling of Parts 3 and 4 and its date.
  *Prereqs:* ρ, σ, ο, τ.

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

- **χ₂ (#11862). The contract, the language specification and the instance plan say what Leo ruled of the specification.** The rows of 5.13 marked "after θ₁", in the words of his ruling at that gate, and the instance plan's section 5.6 and 5.4.
  *Signal:* the amended sentences on main.
  *Prereqs:* θ₁.

- **ω (#11863). Close.** The terminal stamp of this PRD and its manifest, as the project's rule for a PRD's close requires.
  *Signal:* the committed header.
  *Prereqs:* every other leaf.

### 12.3 Order

α and χ₁ start at once. β follows α, and γ₁ follows β. Three leaves follow γ₁: γ₂, ε₁ and δ. γ₂ and ε₁ both add rows to the host's answers (`host/answer.rs`) and a word to the runner's list, and both extend the second output; they serialise on those files. ε₂ follows γ₂, ε₁ and δ. After ε₂: ε₃, ζ and ι, each in its own file of the solve's body or of the runner; ε₃ and ι both touch the runner's `solving.rs` and serialise on it. η follows ε₃ and ζ, because ε₃ removes the feature whose attributes sit in `decision.rs`, which η rewrites. θ₁ reaches Leo after ε₃, ζ and η and after the verification gate #11881 (section 11), and χ₂ follows it. κ₁ follows γ₁ and ε₁ and can run beside the reference. κ₂ and λ follow κ₁, ζ and ι, and λ also follows the verification gate #12000 (section 11.1); μ, ν and π₁ follow λ; ξ follows κ₂, μ and ν. ρ follows ε₃, η and ξ; σ follows ρ; ο follows σ; π₂ and τ follow ο. θ₂ reaches Leo after ρ, σ, ο and τ. υ and φ wait for the geometry and compute kinds. ω is last.

The longest chain before the sweep: α, β, γ₁, γ₂, ε₂, ζ, λ, μ, ξ, ρ.

### 12.4 The manifest

`docs/prds/solve-on-the-core.capability-manifest.md` and its YAML twin were written when this PRD was decomposed. Each leaf's bindings are of five sorts: a capability the leaf builds, bound to a check that its word is in the runner's list, that a scenario's test exists, or that a file exists; a capability an earlier leaf builds; a capability of another plan's task; substrate on main, bound by a pointer; and a failure or a refusal the leaf makes fire, bound to the catalogue entry that pins it.

### 12.5 What the decomposition changed

The plan above was filed on 2026-12-13 by a team: three seats drafted the task records, one the capability manifest, and a critic read the batch against this text. Where a task differs from the text that Leo approved, this section says so, and the task is right. Nothing here changes a ruling or an expected answer.

- **Two runs of one entry.** An entry that lists candidates is run with the reference as soon as every word it needs that is not a search's word is built; its run with the searches waits for every word but `nested-point`. A row is compared in each run that is ready: a real value exactly with the reference and, with the searches, within the tolerance a search states. The word `nested-point` gates rows and not a run: the row marked "before `nested-point` is built" is compared until leaf τ builds the word, and the rows that need it from then on. The runner's rule until now was that an entry runs only when every word it needs is built, under which most entries would not have met the reference before gate θ₁. Leaf α builds the change (section 5.11).
- **Which entries are a leaf's signal** is computed from each entry's `Needs` line and the order of 12.3, and is in each task's text. Leaves γ₁, γ₂ and ε₁ release no entry on their own landing, because every entry that needs their word also needs `reference`, `objective` or a search's word: their signals are their scenarios (I7, I8) and a test of their own over the corpus's models, named in each task. Four entries have neither candidates nor a search's word and run when their words land: `structure-controlled-by-same-solve-unknown` at δ, `objectives-from-two-places-on-one-solve-refused` and `objective-undetermined-under-fitting-trial` at ζ, and `braces-constructor-auto-stays-compile-error`, which runs from α.
- **An entry that needs the words of two leaves neither of which waits for the other** runs when the later of the two lands, and that leaf makes it pass or disputes it. Twenty entries that pin what a decision carries (`solve-report`, leaf η) and need a search are of this kind.
- **Scenario names.** The ids H1, H2 and H3 of section 10 already name tests of the instance plan. This PRD's are `scenario_h1_solve` (η), `scenario_h2_solve` (δ) with `scenario_h2_solve_refusals` (ζ), and `scenario_h3_solve` (π₂).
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
- **Added on 2026-12-14, by Leo's ruling of escalation esc-11874-3.** Gate θ₂ (#11858) also brings the language specification's 9.3 on a strict `auto` bounded on one side, with whether that compile-time error stays on the new engine, and its 8.9, category 3 of the candidate errors; leaf μ (#11849) adds an entry for a one-sided `auto` that the compiler cannot prove; the decision task #11864 carries a fifth question, a warning of possible loops from declarations. Task #11874 made the contract and language-specification changes he approved that day.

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
| 2.2 second: a part's own terms | ε₁ for a term's cell; ζ |
| 2.2 second: the three cases; the refusals; objectives of one sense; the note for a container's objective | ζ |
| 2.2 second: the cost forms | ν |
| 2.2 third: the default | ζ for listed candidates; μ over real numbers |
| 2.3: no value fits, decided, not unique unknown by unknown | ε₂ |
| 2.3: `auto(free)` | γ₁ for the mark; ζ |
| 2.3: just inside a strict bound; no bound on that side | λ |
| 2.3: an unknown whose presence is undetermined | ε₂ |
| 2.4: nesting | ε₂, scenario I9; λ for a search that follows the inner answer |
| 2.5: loops, and their report | γ₁ for what an argument reads; δ for the report node; η for the report |
| 2.6: terms of a sum; an objective that is not a sum; rewrites | γ₁, ε₁ and ζ |
| 2.7: the three failures | δ and ε₂; ζ for a refusal |
| Part 3: C1 | ε₂, rule 5 |
| Part 3: C2, C3 | exact in ε₂ and κ₂; tested in λ, μ, ν, ξ |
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
| `declared-intent-consumed-or-diagnosed` | an objective the plan does not build; a container's objective that does not reach a child; `auto(free)`; a seed written inside an `auto`; a setting | a failure naming the objectives; a note; a warning; used or reported by leaf φ; a setting no search reads is refused by the settings table |
| `indeterminate-attributable-transient` | a constraint left out of a choice; an unknown with no value | each is undetermined with a cause and a class. "None found" says what would clear it: a setting, a bound, a search that does not exist yet |
| `placeholders-owned-and-loud` | "not built yet"; "blocked"; a waiting entry | each names its owning task; the waiting counts are committed; the sweep's table holds every "not built yet" and every blocked unknown |
| `diagnostics-carry-codes` | every new failure, note and warning | rule 7 |
| `module-sccs-only-shrink` | the new crate; the instance crate's two new public modules | rule 10 |

## 15. Open questions (tactical; decided by the leaf named)

1. **How an expectation writes a decision and what it carries** (α).
2. **Which spaces the steps of a solve, a decision node, a report node, a term's cell and a measure use, and whether a measure is a child of its constraint or its sibling** (δ, ε₁).
3. **How the dev-dependency is wired if the workspace's feature-union crate objects** (β). The fallback is a small runner target in the new crate that reuses the instance crate's runner as a library module behind a feature.
4. **The form of the simplex search's interface** (λ): what it asks for and what it is told.
5. **The sweep's table format, how a source with several roots is asked, and whether part of the sweep runs in the offline lane** (ρ). If the sweep adds more to the merge gate than the instance crate's tests cost today, ρ keeps a committed sample on the gate and moves the rest to the offline lane, and says so in its report.
6. **What the measure holds for a connective that is not `and`** (ε₁): the existing residual code has a form for `or` and for an implication.
7. **How the flat problem's module reaches a unit** (κ₁): `problem` carries each constraint's and each cell's unit key, or the module reads the member tables.

## 16. What is not settled, and what would settle it

- **The specification's text.** Its Part 5 lists fourteen points. Settled by gates θ₁ and θ₂.
- **Everything section 5.7 gives the objectives design.** Settled by task #11678.
- **The pass of 5.3.** A starting form. Settled by leaves γ₁ and γ₂ under the entries.
- **Whether a decision node declared by the planning node keeps every ring answer.** The core decides whether a solve follows an outer trial by what it took in, and treats an unknown as a place that reads its opener. Here the unknown's cell reads a decision node that reads the solve. It can first be seen when a solve runs. Settled by leaf ε₂, scenario K8, on the two entries that pin a ring (`braces/braces-constraint-reads-sibling-solved-value`, `unknowns/sibling-or-self-result-arguments-cycle`). If it does not hold, each solve declares its decision nodes from its own result, as the test solver does, the planning node passes each unknown's step to its solve, and ε₂ records the change in 5.4.
- **Whether the stepped search has the power of the existing numeric solver** on the tracked sources. Nothing was run. Settled by leaf ρ: an unknown the old engine decides and the sweep does not is escalated.
- **Whether a search driven through trials reaches the tolerance it states** on problems of several unknowns. Settled by leaves λ and ρ.
- **Whether the two evaluators give the same bits.** Expected, not shown. Settled by leaf ο; if they do not, the leaf escalates with the tolerance it would need.
- **What a trial costs after #10570, and what the corpus and the sweep cost in the merge gate** once real unknowns are searched by trials. Every figure here was measured before #10570 landed. Settled by leaves ρ and σ, which commit the counters.
- **How a search reads a result that is not deterministic.** Settled by task #10611 and leaves υ and φ.
- **How many existing entries change under the reference.** The test solver tries the k-th value of every unknown together; the reference tries every combination and can find several that fit. None of the 45 entries that list candidates writes an objective, and eight were sampled, each with one fitting candidate by design. Settled by leaf ε₃.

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
