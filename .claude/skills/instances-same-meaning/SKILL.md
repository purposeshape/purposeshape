---
name: instances-same-meaning
description: "Check a change to the instance kinds of the new evaluation stack (crates/reify-eval-instances), to the second output of the compiler (crates/reify-eval-source) or to how the expression evaluator reads under them (crates/reify-expr) against the promise that a design means the same however it is written: naming a value or an unknown, wrapping an expression in a function or a let, moving a constraint into a sub's braces, reordering operands, members or definitions, renaming, spelling a guard, a quantifier or a recursion another way, and one definition placed in any role. Use when a change touches crates/reify-eval-instances/src (guards.rs, declaration_choice.rs, declarations.rs, problem_node.rs, summary.rs, cell.rs, cell_result.rs, verdict.rs, arguments_verdict.rs, made_arguments.rs, structure_value.rs, as_value.rs, member_evaluation.rs, adapter/), crates/reify-eval-source/src (default_roots.rs, can_read.rs, unit_content.rs, guard.rs, group.rs, braces.rs, auto_placement.rs, member_table.rs), or eval_binop, eval_kleene, decided_by_left, eval_quantifier or eval_user_function_call of crates/reify-expr/src/lib.rs, or crates/reify-eval-instances/tests/same_meaning/; when that test fails; or when asked whether a refactoring of a .ri source can change what it evaluates to. NOT for: a stale answer after an edit (the corpus runner's edit entries; in the core, eval-core-snapshot-function), where a stored result is found in the core (eval-core-store-validity), what a real solver chooses among several feasible values (docs/prds/solve-on-the-core.md), whether one program's answers are right (the corpus), or the old engine (crates/reify-eval)."
---

# A design means the same however it is written (the instance kinds)

**The property.** Two paths declared alike, reading equal contents, get equal results, and the second costs no body run. Every pair of programs the rulings call equivalent gives equal answers at every path both have. (Statement T7 of the model-checking catalogue; its entries I1 to I11 and C2.)

**The harm when it breaks.** Giving a value a name, moving a constraint into a sub's braces, reordering members or spelling a guard another way changes what a design evaluates to. An author then cannot refactor a `.ri` source without re-checking it by hand.

The check needs no reference meaning: it compares two runs. It writes small `.ri` programs, each in two ways, compiles both with the real second output (`reify_eval_source::compile_entry`), evaluates both on fresh hosts of the real instance kinds (`reify_eval_instances::Host`, with the test solver of decision D8), and compares the answers path by path through a map between the two programs' paths. It is a bounded exhaustive walk, not a model and not a proof: a pass covers the programs and bounds below and nothing else. No tool verifies `.ri` sources, and no verifier that runs on Rust is installed on this host; the question is about what the built crates answer, so a hand model of them would only show that the model is right.

It complements the corpus (`crates/reify-eval-instances/tests/corpus/`), which pins one hand-traced answer per entry, and the corpus runner's two-places run (`tests/corpus_runner/two_places.rs`), which asks each corpus entry at its root and at one sub given nothing. A fault that changes both ways of writing alike is invisible here and is the corpus's to catch.

## Run it

```
cargo test -p reify-eval-instances --test same_meaning -- --nocapture
```

Seventeen tests: eleven walks of pairs, the walk of places, the walk of the known finding, one test that the judge tells two different designs apart, and three unit tests of the expression rewriter. About 47 s of wall time and 112 CPU-seconds after the build, in the dev profile, at a load average of 170 on 32 cores (2026-12-14); the slowest single test takes under 40 s. `cargo` is the trampoline on PATH (see `CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line per law with what its walk reached. Every walk is in the gate; there is no wider walk.

To run one law, give its test's name, for example `gate::a_guard_means_the_same_however_it_is_spelled`.

## What it does

Code: `crates/reify-eval-instances/tests/same_meaning/`.

A **law** (`laws/`) is one way of writing a design otherwise that the rulings say changes no answer. It gives **pairs** (`pair.rs`): a left program, a right program, what is **held** of them, and what the law **leaves out**. Five things can be held:

- two paths answer alike, one in each program;
- the verdicts at several paths of the left program, taken together, are the verdict at one path of the right (a `forall` block against the `forall` expression);
- the two programs have the same default roots;
- the right program runs no more solve bodies than the left;
- the two programs run the same bodies, kind by kind. The judge refuses a pair that holds this and adds things, since the right program is then asked for more.

What a law leaves out is the class of an undetermined verdict, where it says so, and the things only the right program has (`LeftOut::added`): a cell, a constraint's verdict, an instance, a purpose instance. The right program is asked for each, and a summary at or above it is held to count what the left's counts plus what each comes to, as `src/summary.rs` counts it: a cell that failed among the members; a verdict in the constraints group; an instance's summary group for group, or the instance itself among the members where it failed or its presence is undetermined; a purpose instance's whole summary in the purposes group. A summary that breaks this names the groups it differs in.

For each pair the walk (`walk.rs`) compiles both programs, asks each on two fresh hosts, once in the order of the pair's paths and once in reverse, and fails if:

1. a program does not compile, or the test solver refuses its candidates;
2. a host's core reports a fault of itself (every host runs in the core's debug mode, contract 4.4);
3. one program answers a path differently in the two orders;
4. something held of the pair is broken (`judge.rs`).

It counts what the left program's answers reached (`reached.rs`): values, undefined values, absent and present members, each verdict state, each failure, summaries that count something, pairs that ran a solve, and paths that agree only apart from what the law leaves out. Each law names the counts it must reach, and a walk that leaves one at zero fails, so a law that passed because its programs answered nothing of interest does not pass.

The laws about expressions (I3, I4, I7, I10) write their cases into one root definition, `Top` (`bench.rs`), sixteen cases to a program. It declares a few names a case may read: `a` and `b` with values, `u`, `ub` and `lu` with none (a root's parameters), `on` and `off`, and `ra` and `rc`, which each read a cell on a ring between two subs and so answer blocked. A case may also read the literals `0`, `1`, `true` and `false`; a literal decides an `and` or an `or` before any cell is read. Their expressions come from a small model of the language's expressions (`expr.rs`) with three rewrites: operands changed places, a subexpression taken out, a quantifier written out.

The walk of places (`places.rs`) is I5. One program puts the definition `B` at eleven places. For every ordered pair of them, a fresh host answers twelve paths below the first place and then the same twelve below the second. The second must answer as the first, and must run no body, except as "The list of the rewrites" says for I5.

## The list of the rewrites

The normative copy is the head comment of each module of `laws/`, and of `places.rs`: the two ways, the map of paths, what is left out, the side conditions, what is varied. This table is its summary.

| Entry | The two ways | Map of paths | Left out | Walked over |
|---|---|---|---|---|
| I1 `naming_a_value` | `sub d = Widget(p: Plate(t: T))`, and `let c = Plate(t: T)` with `sub d = Widget(p: c)` | the same, except the made instance: `Asm.d.p/made[0]` is `Asm.c/made[0]` | the receiving sub's own summary; the class of an undetermined verdict | T meeting the plate's constraint, breaking it, a root's parameter with no value, `undef`; the receiver reading the value back or not; the sub's call form and braces form; the value given to two subs (values only); the model of the ruling on Q-I3 under six lists of candidates. 26 pairs |
| I2 `naming_an_unknown` | `sub a : Beam { len = auto }`, `sub a = Beam(len: auto)`, and `let n : Length = auto` with `sub a : Beam { len = n }`; and one argument in the braces form and the call form | the same, except the unknown: `Asm/auto[a.len]` unnamed, `Asm.n` named | `/problem` | six lists of candidates; an owner's constraint that agrees, contradicts or is absent; the owner a root, or a sub whose parent's constraint only checks. 113 pairs |
| I3 `function_call` | `f(A, B)`, and `f`'s body with the arguments in place of its parameters | the same, except an instance the body makes: `Top.d/made[0,0]` wrapped is `Top.d/made[0]` inline | nothing | nine functions (each operator, and two with an operator under another) over every pair of the bench's names; a constructor call wrapped; an unknown passed through a function into a made instance. 25 pairs, 599 held |
| I4 `extracted_let` | `let x = C[e]`, and `let t = e` with `let x = C[t]` | the same; an instance `e` makes moves from `Top.x/made[0]` to `Top.t/made[0]` | the class of an undetermined verdict. The summary's failed members are held exactly, the new `let` counted where it failed | every one-operator expression over the bench's names, and a condition, a `not` and an operator under a comparison; each subexpression outside an arm, the whole included; a constructor call a field is read out of. 83 pairs, 2,402 held |
| I5 `places.rs` | one definition at eleven places of one program: a root; a sub given nothing, given its default in braces, given it in the call form, and two levels down; two elements of a list; an element of a keyed collection; a made instance, with and without an argument; an opened value | each path below one place is the same path below the other | the body runs of the instance node and its `/problem`, asked first; and two costs between places that are given the parameter differently, below | 110 ordered pairs, twelve paths each |
| I6 `braces_constraint` | `sub m : D { constraint C }`, and `sub m : D2` where `D2` is `D` with `C` added | the same, except the constraint: `Asm.m/braces/constraint[0]` is `Asm.m/constraint[k]` | the sub read as a value; `/problem` | C holding, broken, or over a member given an undefined argument; C over the sub's own unknown under five lists of candidates. 30 pairs |
| I7 `operand_order` | an expression, and the same with the operands of one `+`, `*`, `==`, `and` or `or` changed places, or one quantifier's list reversed | the same | nothing | every such pair of the bench's names; each again under a second operator, under a `not`, as a condition and in an arm. 40 pairs, 1,147 held |
| I8 `guard_spelling` | a `where` block, and the guard on each member; `where` with `else`, and the guard with its `not`; a covering `match`, and a guard per arm | the same | nothing of a member. The guard cells the second spelling adds are counted in the summary where they failed | the guard true, false, a root's parameter with no value, and a cell that reads a ring; the match's discriminant each variant and with no value. 11 pairs |
| I9 `member_order` | a definition, and its members in another order; a file, and its definitions in another order; a program, and a member or definitions renamed | by member name the same; `Asm/constraint[k]` follows the constraint; a renamed member or root has its new name | a value of a renamed definition, or of a definition whose member is renamed | all 119 other orders of five members; all 23 of an unknown, its two constraints and a reader; all 5 of three definitions; five shapes of a member written before the `let` or parameter it reads; two renamings. 154 pairs |
| I10 `quantifier` | `forall i in [e1, e2]: q(i)`, and `q(e1) and q(e2)`; `exists` and `or`; the block `forall v in [...] : constraint q(v)`, and `constraint forall v in [...]: q(v)` | the same; the block's verdicts `Top/constraint[k][j]` together are the expression's `Top/constraint[k]` | for the block: the summary, which counts one verdict per element by ruling, and the class | both quantifiers, three bodies (one decides the quantifier by a literal at an element that is 0 and reads a failing cell at every other), every list of one to three of the bench's `Int` names. 119 pairs, 3,451 held |
| I11 `recursion` | `sub child = Node(n: n - 1) where n > 0`, and one definition per level, `Node3` down to `Node0` | the same, level by level; the same default roots | an instance read as a value; the last written level's child | the depth asked for, none to three, and a depth with no value. 5 pairs |
| I12 `outside_an_instance` | an instance `I` that owns an unknown, and the same program with one edit outside `I` that leaves its arguments and braces as they were: a container constraint over the unknown added, or changed from a form that holds to one that does not; a sibling whose own constraint reads the unknown through its argument; a purpose applied to `I` | the same. Held: every path at or below `I` (for a made instance, the value holding it and the value opened from it too), and the container's summary | the outside thing, which the container's summary counts as the right program answers it. A changed constraint's left form counts nothing, so the change is walked only where the unknown has a value | `I` a sub, a list's element, a keyed collection's element, a made instance; a list of candidates exactly one value fits, and one none fits; each outside thing violated at the value the unknown takes. 26 pairs |
| I13 `added_purpose` | a program whose definition applies a purpose that holds, and the same with one `purpose` line written before it, whose constraint reads an unknown and is violated at the value it takes | the same, except the applier's purposes: `X/purpose[0]` is `X/purpose[1]`. Held: the unknown, the cell reading it, the owner's constraints, summary and problem, the applier's problem, the existing purpose and its verdict, the summary at every level; and that the right program runs no more solve bodies | the new purpose instance, whose summary every summary at or above it counts in the purposes group, so they differ only there | the applier: the root over its sub, a sub's definition over its own sub, the owner over itself; the guard: none, true, false, a parameter with no value; the read: direct, through an instance the purpose's expression makes, through an applied constraint definition. 36 pairs |
| I14 `false_guard` | a member under `where off`, and another declaration in its place under the same guard, or something only it reads changed; a guard nested under the false one, and that guard's condition changed | the same. Held: every path outside the member, the member's own (absent on both sides), and, where the two declarations are of one kind, the same bodies run | `/problem`; the `let` only the member reads, where that is what changed; body runs where a `let` and a sub replace each other, since the member's own node runs one body of its kind to answer absent (nothing below it runs) | a `let` by one reading the unknown or making an instance from it, a sub by another definition's, a `let` by a sub and back, a constraint over the unknown violated at its value by one satisfied there and back, each in a block and on the member; the nested guard `on` against a cell on a ring and a parameter with no value. 18 pairs |
| I15 `unread_member` | a program, and the same with one member added that nothing reads | the same for every path the left program has, each constraint by its index among the constraints. Held too: the same default roots, and that the right program runs no more solve bodies | the added member, which every summary at or above it counts as the right program answers it (a cell where it failed, a sub's summary group for group); the problem of the definition it is added to, which lists an added sub as a child and names an argument's expression by its unit's place among the definition's units (`UnitId`), which a member written before it moves. Side conditions: the member is no parameter, `pub let` or `auto`; its name is new to the definition and no braces name it bare (Q-I8, below); its type's definition is already used, so the default roots stay; nothing reads `self.children`, `self.members` or `self.descendants`; no children limit is set | a `let` with a value, one reading a parameter with no value, one reading a cell on a ring, a sub whose constraint is broken; written first, before the constraints (which follow each definition's first member) and last; in the root and in the sub's definition that owns the unknown. 24 pairs, 528 held |
| C2 `equal_content` | `Peg(w: 12mm, h: 7mm)`, and a value of that content by another way: arguments in another order, one computed, a default left out, a function, a sub read as a value in either form | the same; where both ways are calls, the instance each makes too (`Top.v/made[0]`, `Top.v/made[0,0]` inside the function) | the root's summary; the instance made, for a sub read as a value | six ways, with and without a constraint the content breaks. 12 pairs |

**I5's two costs.** A place is given the parameter as nothing (it evaluates the default), as a written argument (its parameter's cell evaluates it), or as a value handed over (a made instance's argument, an opened value's field). Between two places that differ in that, and only there:

- The parameter's own cell may run, between a place handed the value and one that works it out. A default and an argument written with the same expression are one computation, and share it.
- The verdict on arguments and the summary that reads it may run, between a place given the parameter and one given nothing. The verdict names the parameters it is about, so the two verdicts differ in content though both answer satisfied.

The catalogue's entry said "no body run beyond the cells whose argument is written differently". The rule above is what the crates do, measured on 2026-12-14; every answer is equal.

**Pairs that are not on the list.**

- Two nested guards, and one guard that is their `and`. The approved rule reads the outermost guard first and stops at the first that is not true (instances PRD 5.4), so the two differ where the outer guard is undefined or false. Catalogue question Q-I1 proposed changing that; it was left as it was on 2026-12-01.
- Regrouping operands, `(a + b) + c` against `a + (b + c)`.
- A function whose parameter is used twice, or inside an arm or a quantifier's body.
- Adding a member that a user's braces name bare. A parameter or a `pub let` added to a definition silently rebinds that name in the braces of every use of it, so the answers there change. Catalogue question Q-I8 asks whether that should be refused at compile, as a private `let` of that name is; no ruling changes it, so I15 adds neither.

## The known finding

On main, **member order decides what a `let` written before the `let` it reads compiles to** (found 2026-12-14). The existing compile, which the second output takes names and types from, types a `let` it has not reached yet as a bare `Real` where it is read. Four pairs show it (`member_order::A_LET_BEFORE_THE_LET_IT_READS`):

- `let a = b + 5mm` written before `let b = 10mm`, beside `constraint a > 0mm`: the program is refused, "dimension mismatch in comparison: Real vs Scalar[m]". With `let b` first it compiles and `a` is 15 mm. The same with both typed `: Length`.
- `let a = double(b)` written before `let b = 10mm`, and `let a = sum(1, b)` before `let b = 2`: the program compiles and `a` is right, but the constraint over `a` is given no unit, answers the failure "no kind supplied", and the summary counts one failed constraint. With `let b` first the constraint is satisfied.

Five nearby shapes answer alike in both orders and are pairs of I9 itself: `b + 1`, `b * 2.5` and `b / 2` over an `Int`, a constraint written before the `let` it reads, and a `let` written before a parameter.

The defect is owned by task #6584 (the old compiler's order-sensitive typing of a `let`, pending). The test `gate::a_let_written_before_the_let_it_reads_is_still_typed_by_member_order` evaluates the four pairs on every run, prints what each shows, and **fails once one of them answers alike**: move that pair among I9's own (`READING_A_LATER_LET` in `laws/member_order.rs`) and drop it from the finding. If the ruling on #6584 is instead that a `let` must be written before it is read, the pairs leave the check and go under "Pairs that are not on the list" with that ruling.

## Rulings and built answers the check carries

- **An instance made by an argument's expression is the writer's** (Leo, 2026-12-01, catalogue question Q-I3). I1's last family is the model the ruling was given on: the receiving motor decides its own `shaft_d` whether the flange made from it is written inline or named first.
- **The class of an undetermined verdict can change when an expression is split** (instances PRD 5.4 and decision D10(h); catalogue question Q-I4, left as it was). I1 and I4 leave the class out; I3 compares it, since a function's parameter keeps the class of its argument (D10(d)).
- **A guard whose condition fails is one failed member for each time it is written.** A `where` block has one guard cell and the same guard on three members has three, so the summary counts one failed member against three. That is what the guards leaf built for catalogue question Q-I2, which no ruling settles; I8 holds the count exactly with each added guard cell counted.
- **A summary counts a cell the rewrite adds where it failed** (the catalogue's side condition on I4).

## Coverage record

Last confirmed on 2026-12-14 against main `19c753f111` ("Merge task/8833 into main"), the base of the branch that added the check: every walk passed there with every count it requires above zero. On main, the sync commit is the merge that landed the check, `git log -1 --format=%H --grep='^Merge task/rewrite-equivalence-check into main' main`. The check describes these:

| Crate | What |
|---|---|
| `reify-eval-instances/src/guards.rs`, `declaration_choice.rs`, `presence.rs` | how a guard test is read for a then-branch, an else-branch and a match arm (`guards::test_reading`); rule E's outcome (`declaration_choice::decide`) |
| `declarations.rs`, `instance.rs`, `collection.rs`, `elements.rs`, `step_map.rs` | what each node is declared with at a root, a sub, an element, a made instance and an opened value; what a cell binds (`AT_ROOT` only where it has no unit) |
| `cell.rs`, `cell_result.rs`, `member_evaluation.rs`, `adapter/` (`rounds.rs`, `make.rs`, `open.rs`) | how a cell is evaluated from a default, a written argument, or an argument it was made with; a value opened at `/open` and in mid-expression; `CellResult::content` |
| `verdict.rs`, `constraint.rs`, `arguments_verdict.rs`, `forall_block.rs`, `forall_values.rs` | verdicts and what they are about; the block's per-element verdicts |
| `summary.rs`, `summary_result.rs`, `made_list.rs` | what a summary counts and whose made lists it reads (rule B) |
| `problem_node.rs`, `argument_unknowns.rs`, `unknown.rs`, `decision.rs`, `written_arguments.rs`, `written_braces.rs`, `given_arguments.rs` | what an instance tells a solve: its unknowns, written or named, its constraints, the braces' included, its children |
| `made_arguments.rs`, `structure_value.rs`, `as_value.rs` | the arguments a made instance takes; a structure value's content |
| `test_solver/` | the solver of decision D8, which the unknown families run under |
| `reify-eval-source/src/default_roots.rs`, `member_table.rs`, `guard.rs`, `group.rs`, `braces.rs`, `auto_placement.rs`, `can_read.rs`, `unit_content.rs`, `reached_functions.rs`, `recursion.rs` | the second output: member tables, guards and groups, braces, where an `auto` belongs, what a constraint can read, a unit's content, the default roots |
| `reify-expr/src/lib.rs` | under a reader that may answer "not here yet": `eval_binop`, `eval_kleene` and `decided_by_left`, `evaluate_if_reading_every_operand`, `eval_quantifier` and `QuantifierFold`, `eval_user_function_call` |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/rewrite-equivalence-check into main' main)" -- crates/reify-eval-instances/src crates/reify-eval-source/src crates/reify-expr/src/lib.rs crates/reify-expr/src/making.rs
```

If it prints anything, read the diff against this record before trusting a pass. Move the sync commit forward only after you have confirmed, at the new commit, that the laws still reach the code that changed: the check passes, the counts are above zero, and for a change to a rule the broken variant for that rule below still fails. Use `/maintain-formal-verification-skill` to do that as a pass of its own.

## Shown to fail

Each of these was applied to the source as a scratch change at the commit that added the check (I12 to I16's at main `7f4c1d798b`, the base of the branch that added those laws), the command above was run, and the change was dropped; the tree was clean before and after each. Every law, and the walk of places, fails under at least one. A row names every walk that failed, with how many of its pairs.

| Broken variant | Caught by |
|---|---|
| `cell.rs` and `declarations.rs`: every cell binds and reads whether its instance is a root (`AT_ROOT`), not only a cell with no value given | I5 alone, and by body runs alone: 76 problems, the first `S.b.d`, a sub given nothing, costing one run of `instances.cell` after `B.d`, a root, was answered. No answer differs anywhere |
| `summary.rs`: the summary reads the list of what was made of its first maker only | I1, 10 of 26: `Plate(t: 1mm)` given to a sub. Inline, the root's summary counts the made plate's violated constraint; named, it counts nothing |
| `problem_node.rs`: a problem does not list the unknowns written as a sub's arguments | I2, 32 of 113: `Asm/auto[a.len]` is undefined where the named `Asm.n` is 70 mm |
| `eval_user_function_call` (`reify-expr`): a function is not entered when an argument is undefined, under the reader that may answer "not here yet" too | I3, 8 of 25: a call given an argument with no value answers undefined where its body written out answers false |
| `summary.rs::count_others`: a member that failed is not counted | I4, 74 of 83, and I8, 2 of 11: the summary of the program with the extracted `let`, or the guard written again, should count the added cell that failed, and counts none |
| `problem_node.rs::problem_of`: nothing written in a sub's braces is listed | I6, 10 of 30: `constraint s >= 20mm` over the sub's own unknown, tried at 12, 25 and 20 mm. In the braces the unknown is 12 mm and the constraint violated; in the copy of the definition it is 20 mm |
| `eval_binop` (`reify-expr`): an arithmetic or comparison operator does not evaluate its right operand once its left is undefined | I7, 6 of 40, and I3, 6 of 25: `u + ra` is undefined where `ra + u` is blocked |
| `decided_by_left` (`reify-expr`): the right operand of an `and` or `or` its left decides is not read | I7, 4 of 40 (`false and rc` is false where `rc and false` is blocked); I10, 27 of 119; I3, 3 of 25; I4, 2 of 83 |
| `guards::test_reading`: an else branch under an undefined guard holds | I8, 1 of 11: `where ub { … } else { let e = 2mm }` gives `e` 2 mm where `let e = 2mm where not ub` is of undetermined presence |
| `default_roots.rs::group_used`: only a use by a definition written earlier counts | I9, 6 of 154 (three definitions in another order have other default roots), and I11, 5 of 5 |
| `eval_quantifier` (`reify-expr`): the loop stops at the element that decides it, under the reader that may answer "not here yet" too | I10, 12 of 119: `forall i in [0, a]: if i == 0 then false else rc` is false where its unrolled form is blocked |
| `recursion.rs::report_unguarded`: a recursive sub is reported although a guard holds it | I11, 5 of 5: the recursive program is refused and its levels written out compile |
| `MadeArguments::for_parameter`: a made instance takes only the first argument its call gave | C2, 4 of 12: `Peg(w: 12mm, h: 7mm)` is `Peg{h: 5 mm, w: 12 mm}` where the sub given the same is `Peg{h: 7 mm, w: 12 mm}` |
| `cell.rs`, `CellKind::run`: a cell whose declaration choice answers absent evaluates its unit anyway, and answers absent | I14 alone, 2 of 18, by body runs alone: under `where off`, `let x = Tag(k: n).k` runs the bodies of the instance it makes (one more instance, cell, summary and verdict on arguments) where `let x = 1` runs none. No answer differs |
| `problem_node.rs`, `Listing::table`: each applied purpose instance is listed as a child of its applier, so a trial walks it (with `step_map.rs` giving its step an answer). A purpose's constraints joined to a solve's problem | I13 alone, 36 of 36: every applier's `/problem` lists the new purpose instance; where the owner applies it to itself, `Asm.i.b` is undefined where it was 3 mm |
| `test_solver/trial.rs`, `Walk::holds`: a trial also reads the verdict of each constraint its instance's writer lists, and turns the candidate down where one that depended on it does not hold; with the solve given its instance's writer wherever the instance is no root (`instance.rs`, the `Solve` it is declared with) and a made instance's writer its maker's instance (`declarations.rs::made_instance`). An instance's unknown solved jointly with its container's constraints | I12 alone, 8 of 26 (6 of 26 without the made instance's writer): with `constraint self.i.b >= 5mm` added to the container, `Asm.i.b` is undefined where it was 3 mm. The sibling and purpose edits pass: the variant joins only the container's own constraints |
| `instance.rs` (`DeclaredConstraint`, `constraint_steps`, `Declared::constraint`) and `problem_node.rs` (`Listing::member`): constraints are numbered by their place among the members, not among the constraints | I15, 16 of 24: with `let z = 4mm` written first in the root, `Asm/constraint[1]` is satisfied in the left program and absent in the right. Also I4, 59 of 83; I6, 4 of 30; I9, 100 of 154; I12, 12 of 26; I1, I7, I8, I11 and I14 by their counts alone (a verdict state left at zero); and the judge tests `two_designs_that_differ_are_told_apart` and `a_summary_is_held_with_what_the_right_program_adds_counted` |

**Not caught, or not cleanly.**

- **A fault that changes both ways of writing alike.** The check compares two runs, so it cannot see one. An earlier form of C2 showed the limit: its value's `h` was the parameter's default, and the last variant above passed, since every way then lost `h` alike. Vary each thing a law's programs give away from its default.
- **The core's key** (`Key::then` hashing no contents): the walk did not end. See "Not covered".
- **I11 has no variant of the evaluation's.** Nothing in `reify-eval-instances` is specific to a definition that uses itself, so its two variants are of the second output: the default roots and the refusal of an unguarded recursion. A fault in how a level's results are shared with the next would be the first to show there alone.

## Reading a failure

A failed walk prints the law, how many pairs failed, and the first three in full: what was chosen to make the pair, each thing held that the answers break, and both programs as source. An answer is printed in words: a value as `reify_ir` displays it (`0.012 m`), a verdict by its state and class, a summary by what each group counts. The programs are whole, so either can be saved as a `.ri` file and given to a corpus entry or a scenario test to replay.

The walk of places prints one line per problem: the two paths, the two roles, and either the two answers or the kinds whose bodies ran at the second place.

Real fault, or fault in the check:

- **"is … in the left program, but … in the right"** is the property failing: one design, written two ways, answers differently. Suspect the crates when the change under review touched the code the law covers. Suspect the check when the left answer is not what the design means either: a fault that changes one program's meaning belongs to the corpus, and here it may show for the wrong reason.
- **"asked in order, but … asked in reverse"** is one program answering by the order of asking. That is a fault of the crates, though not of this property; the corpus runner's two orders and the core's snapshot-function check are the instruments for it.
- **"these pairs of the known finding now answer alike"** is good news: the defect is closed for those pairs. Do what "The known finding" says.
- **"it does not compile"** or **"the test solver refuses its candidates"** means a program of the check is no longer valid source, or a path of its candidates names no unknown. Either the language changed on purpose (update the law's programs), or the second output refuses something it accepted (a finding).
- **"the host's core reported of itself"** is the core's debug mode disagreeing with an answer it told: a fault of the core. `eval-core-snapshot-function` is the skill for it.
- **"the walk left these counts at zero"** is no wrong answer. A law's programs no longer reach something they must, for instance no solve runs or nothing is violated. Find out why before touching `must_reach`.
- **"cost body runs"** in the walk of places with equal answers is the second half of the property: something a node reads, or is declared with, differs between two places where nothing written differs. `declarations.rs` and the kinds' `content` functions are where to look.

**A finding stays a finding.** If the code on main breaks the property, do not weaken a law and do not fix the crates in the same breath. Report the printed pair, search the task store for it (`search_tasks`, and `get_task` on ids you were given), and bring it to Leo. Only Leo changes the instances PRD's rulings and `docs/evaluation-core-contract.md`.

## When a change is intended

- **A new way to write something that must mean the same**: add a law, a module of `laws/` with the head comment the others have (the two ways, the map, what is left out, the side conditions, what is varied), a row in `laws/mod.rs` and in the table above, and a test in `gate.rs`. Show one broken variant of the crates that it catches, and add the row to "Shown to fail".
- **A ruling changes what two ways mean**: change the law's head comment and its pairs together, and say in the commit which ruling. If two ways stop being equivalent, move the pair to "Pairs that are not on the list" with the ruling.
- **A new kind of member, role or failure**: add it to the family that varies that thing (a place in `places.rs`, a guard in `guard_spelling.rs`, a name in `bench.rs`), and add the count it should reach to the law's `must_reach`.
- **A summary may count differently, or a path is renumbered**: the map of paths in the law's module is where that lives. Keep the count exact, as I4 and I8 do with the cells a rewrite adds, and do not leave a summary out to make a pass.
- **A place may now cost a body run, or no longer does**: `Place::may_run` in `places.rs` is the one rule. A new allowance needs the reason in the module's head comment: what differs in content between the two places.
- **Cost**: the whole binary is 112 CPU-seconds. A pair costs two compiles and four evaluations; the laws about expressions put sixteen cases in a program for that reason. Prefer more cases in a bench program to more programs.

## Not covered

- **A real solver.** Every unknown is decided by the test solver, which takes the first listed candidate that breaks no constraint that depended on it. So I2, I6 and the unknown families of I1, I3 and I9 show that the same constraints bear in both ways of writing. They show nothing about how a real solver chooses among several feasible values, or about objectives (docs/prds/solve-on-the-core.md).
- **A recursion with unknowns** (the rest of I11): what a solve across a recursive instance decides is open in the solve design; the corpus entry `unknowns/solve-across-recursive-instance-left-open` waits on it.
- **Results that are not deterministic** (the rest of C2): the instance kinds have none yet. The core's own tests cover a result whose content is a nonce (`crates/reify-eval-core/tests/eval_core/determinism.rs`).
- **Edits.** Every program is evaluated fresh. That each edit answers as a fresh evaluation is catalogue entry I27; the corpus runner's edit entries and the core's snapshot-function check cover what exists of it.
- **Deeper expressions.** Expressions are one operator over names, and that under one more operator; operands are `Int` and `Bool`. Lengths appear only in the structural laws. No lambda, no `match` expression, no `if` whose arms are rewritten apart from I7's.
- **Sets.** A set is read only through its count, in C2. That a quantifier over a set answers as over a list waits on tasks #11684 and #11685.
- **Ports, connects, generics, two-file programs, placements**: no law writes one. Purposes appear only as the thing I12 and I13 add; no law rewrites a purpose's body or its arguments.
- **Limits.** No program is loaded under a depth or children setting, so I5's permitted difference "a limit check" is never met.
- **Schedules.** One host answers one path per request, run to rest; the two orders of asking are the only variation.
- **The core's store.** A fault in how the core keys or finds a stored result is the subject of `eval-core-store-validity`. With the contents a node read left out of its key (`Key::then`), this check did not end: every walk but C2's was still running after an hour, and was stopped by hand (2026-12-14, on an earlier form of the check). In the gate that is a timeout and no printed pair.
- **The old engine** (`crates/reify-eval`) and the CLI and GUI above it.
