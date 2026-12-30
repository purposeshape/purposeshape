---
name: counts-pass-against-trials
description: "Check a change to the compiler pass that says which constraints an unknown can affect (docs/prds/solve-on-the-core.md 5.3: counts, where a gap can start, the terms that tie unknowns, and the groups one solve decides), or to how the instance layer reads it, against trials on the real engine: every constraint whose verdict or presence an unknown changes is counted for it, every place an undetermined verdict's gap starts at whose answer it changes is said to be one it can affect, every term whose value it changes is used for it, the relation is the same however a design is written, and groups are never too small. Use when a change touches crates/reify-eval-source/src (can_affect.rs, affect_closures.rs, affect_forms.rs, affect_sources.rs, affects_by_handed.rs, argument_holding.rs, handed_in.rs, argument_reads.rs, made_reads.rs, objective_terms.rs, located_term.rs, gap_places.rs, table_affects.rs, table_walk.rs, names.rs) or crates/reify-eval-instances/src (affect.rs, problem_relations.rs, problem_relations/, part_reach.rs, trial_walk.rs, cause_follow.rs), or the reference's acceptance in crates/reify-eval-solve/src/acceptance.rs, or crates/reify-eval-instances/tests/counts_pass/; when that test fails; or when asked whether a solved value can violate a constraint written in its own instance because the pass left the constraint out. NOT for: whether the engine works a trial out right (eval-core-trial-truth), whether two ways of writing a design answer alike (instances-same-meaning), what a solve chooses among fitting candidates (the corpus, the reference's own tests), or the old engine (crates/reify-eval)."
---

# The pass lists every constraint an unknown can affect, however the design is written

**The property.** A compiler pass reads declarations and source only and says, for each unknown (a value written `auto`): which constraints it can affect ("counts"); at which places an undetermined verdict's cause can lie, and which unknowns can affect each ("where a gap can start"); which terms of an objective tie which unknowns; and from those, the groups of unknowns that one solve decides (Leo, 2026-12-08: "By source, per constraint"; the plan's 5.3, leaves γ₁ #11836 and γ₂ #11837). For every design the walk writes:

1. **Cover.** Two trials that differ only in one unknown's value, and give a constraint different states (satisfied, violated, undetermined, absent, of undetermined presence): the pass counts that constraint for that unknown. Where a gap starts at a place in some trial and the place's own answer (its value, or whether it is there) differs between two such trials: the pass says the unknown can affect the place. Where a term of an objective inside the owner has different values: the pass uses it for the unknown.
2. **The same however written.** A sub and a structure value; an inline constructor call and one wrapped in a named function; an expression in place and one named by a `let` first (Leo, 2026-12-08: a `let` is transparent); members in another order; an argument that a path from further out replaces, and none written (Leo, 2026-12-15, "The outermost line holds"). Each pair counts the same constraints for each unknown and has the same groups.
3. **Groups are never too small.** Two unknowns of one owner that one constraint, or one term, is seen to vary with (each in some pair of trials) are in one group of the owner's problem, or both answer "cycle" (catalogue S13 first half, S4).

Only the first is one-directional. The pass may list more than any trial shows, and must where it cannot tell. The walk counts that excess and prints it as a measure; it never fails on it.

Part of statement T6 of the model-checking catalogue (`/home/leo/.claude/spawn-briefs/reify-model-checking-properties/catalogue.md`), gate #11880.

**The harm when it breaks.** A constraint the pass leaves out is not read when a candidate is accepted, so a solved value violates a constraint written in its own instance, the design reports itself solved, and nothing says otherwise. The check of the reference solver (#11881) and the gate of T6 at the sweep (#10955) cannot see this: the solver and its judge read the same relation.

## Run it

```
cargo test -p reify-eval-instances --test counts_pass -- --nocapture
```

Eight gate tests: one per family and one for the pairs. On 2026-12-21, at a load average of 142 on 32 cores, the test binary alone took 8.5 CPU-seconds (6.3 s of wall time) in the dev profile. `cargo` is the trampoline on PATH (`CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line per design with what it reached and the measure, then a total per family. Without it a passing run prints nothing; a failing test prints its family's lines and every broken design with its source.

The **wider walk** is the same families and pairs with each of the owner's unknowns over more values (`Design::widened`: every midpoint and a step past each end for a length, every integer from one below to one above for a count): eight `#[ignore]`d tests in `wider.rs`. The offline deep-test lane runs them in release after merges: they are the twelfth atom of its heavy filterset (`scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`; DA6 of `docs/prds/offline-deep-test-lane.md` has the measured margin). Run them by hand for a change you want checked harder:

```
cargo test -p reify-eval-instances --test counts_pass -- --ignored --nocapture
```

24.8 CPU-seconds for the eight in the dev profile on 2026-12-21. In release, each alone with the test binary run directly, they took 0.8 to 2.4 CPU-seconds and 2.4 to 9.4 s of wall time each (11.5 CPU-seconds together, at a load average of 141), against the heavy tier's 720 s floor. Over more values several candidates usually fit, so the reference decides fewer runs; the wider walk does not require a decided run (the gate does).

## What it does

Code: `crates/reify-eval-instances/tests/counts_pass/`.

A **design** (`design.rs`) is a `.ri` source with a slot for each of its owner's unknowns, and the values each takes. The owner is the root unless the design names an instance below (`Design::owned_by`). An unknown of an instance below the owner is written `auto` in the text, with values for the reference to try (`Design::inner`), so the route "through another unknown" goes through a real inner solve in every trial. An objective of the owner sits in its own slot `{goal}` with its terms as specification 2.6 splits it.

**The judge is trials, never a second writing of the pass** (`trials.rs`). For each combination of the owner's unknowns' values, a fresh host of the instance and solve kinds is given the source with a literal written in each slot, and asked:

- every constraint at or below the owner that any trial finds (from each instance's problem, its children, the instances its relation names below it, and the made lists of its members, `/made[c]` and `/made[c,d]`), a forall block per element;
- where each undetermined verdict's gap starts (`Host::gap`), and at every such place in any trial, that place's own answer;
- each term of an objective inside the owner: the owner's goal, which a trial writes as a `let` per term because an objective that reads no unknown does not compile, and each objective of an instance below, by `Host::term`.

The only thing a trial reads from a problem is where instances are, and how many terms an objective has. Nothing of what the pass says enters the judgement of what varies.

**What the pass says** (`relation.rs`) is read from the design written with `auto`: each instance's `ProblemRelation` as the host answers it at `X/problem`, read down the tree for one unknown at a time, as `affect.rs` documents it. A constraint counts where the unknown reaches its instance whole, or through an unknown or input whose reach names it; a place likewise, and a place the relation does not list counts as affected; a term likewise, and also through the answer of an unknown of its instance whose place an input the unknown reaches can affect, as `PartReach::uses` reads it (specification 2.2, "Used": "the answer of a solve below included"). An unknown whose place the relation does not list, or held deeper, counts there too; at the owner, where nothing is reached through an input, no term counts this way. No design reaches those two cases: as the pass builds a relation (2026-12-27), a term's affectors name only its problem's own unknowns, one step each (`problem_relations.rs`, `affectors`), and `gap_places.rs::places` lists a place for each. So `relation.rs`'s own test, `a_term_is_used_through_an_answer_a_moved_input_can_affect_or_where_it_cannot_tell`, holds all of `PartReach::moves_an_answer`'s cases on Beam's relation read from a host and then edited, with `a.k` for an unknown held deeper; it runs in both binaries that share `relation.rs`. This is how the instance crate's `part_reach` reads the relation, which is `pub(crate)` and so cannot be called from a test binary.

**The harm** (`judge.rs::harm`) is the one check that reads the crate's own reading. The design written with `auto` lists the same values for the reference to try; where it decides every unknown of the owner, the trial at those values must violate no constraint the trials show varying with an unknown of the owner. The harm judges `part_reach`, the walk of a part (`trial_walk::walk_part`) and the reference's acceptance together. A value between listed values is judged at a trial worked out at that point (`Design::pinned`), whose host is asked each varying constraint. That value is the default's midpoint (`docs/prds/solve-on-the-core.md` D15), which η's `answers.rs::bracketed_alone` reaches for a lone fitting value between two that do not.

**Which evidence each check uses.**

| Check | Evidence | Pass side |
|---|---|---|
| cover of counts | the states of a constraint in trials differing in one unknown | `ProblemRelation`, read down the tree |
| cover of places | a gap's starting place's own answer in such trials | the relation's `places` |
| cover of terms | a term's value in such trials | the relation's `objectives`; and, for a term reading an unknown of its instance, that unknown's place in the relation's `places`, which an input the unknown reaches can affect (`PartReach::uses`) |
| groups never too small | a constraint or term varying with each of two unknowns | the owner's `groups`; "cycle" read from each unknown's cell |
| the same however written | the constraints trials find, mapped between the two ways | counts and groups of both |
| the harm | the reference's decision, and the trial at it (listed, or worked out at a midpoint) | the crate's own `part_reach` and acceptance |

The core's dependence flag (whether a read through a trial depended on what was supposed, task #11412) is not used. It cannot be read from outside the crate, since a trial needs a `Cx` inside a body, and "depended" says less than "the verdict changed".

Each family names the counts its walk must keep above zero (`families/mod.rs`, `Family::must_reach`): constraints seen varying, decided runs judged for the harm, two unknowns sharing a link, a gap's place varying, a term varying. A family whose designs stop reaching what it is about fails.

## The families

The normative copy is the head comment of each module of `families/` and of `same.rs`. This is its summary. Lengths take two values each in the gate, an `Int` two, a `Bool` both.

| Family | Ways an unknown reaches a constraint | Designs |
|---|---|---|
| `expression` | the constraint's own expression: in place, through one `let`, through two, an `auto` parameter of the root, two unknowns in one expression beside a third alone | 5 |
| `existence` | whether the constraint exists: a boolean unknown as a guard on a sub, a guard on a constraint that reads nothing of the unknown, a guard through a `let` with its `else`, a guard on a sub, a guard two levels down, a count with a forall block over the collection, a branch choosing between two made instances, a branch inside a constraint | 8 |
| `argument` | through an argument to an instance below, down to a member (`self.d.t` counts, `self.d.w` does not): a sub's braces form, its call form with an expression (`t = u * 2`), a structure value made inline, an `auto` written as a sub's argument, a writer's name read in a sub's braces, a member of another sub read so (`self.e.t` counts, `self.e.w` does not), another sub read so as a value (a function's argument), a forall block over a keyed collection, each of whose entries it reads at the member it names, in the instance's own body and in a sub's braces, two levels of subs, a part broken at the only value the owner allows, an owner one level below the root, two unknowns into one sub; and a claim, an `auto` written by path (slot at the writer's site, `Top/auto[m.leaf.t]`), through one level of subs, through two over the inner writer's own claim, and through a sub declared under `where`; and a value written by path over an argument an inner definition writes for the same parameter | 17 |
| `inner_unknown` | through another unknown the constraint reads, by what that unknown's own solve is given: an owner's constraint on what a child decides; a child's constraint between what it is given and what it decides, read by the owner through a `let` | 2 |
| `function` | a named function's body (of a value, ignoring its argument, wrapping a constructor), and a function value that makes an instance | 4 |
| `gaps` | where a gap starts: a parameter with no value through a `let` (the plan's `Bracket`), an element read past a count (`LetForm`), a division by zero named by a `let` | 3 |
| `ties` | what ties unknowns: a sum (two terms), a constant factor over a sum (`2 * (rail + post)`), a product (one term), a term through a `let`, a product term of an objective inside an instance below, a term inside an instance below that the owner's unknown reaches only through the answer of that instance's own solve; and a term of an objective in a sub's braces that reads the instance that wrote them: a product of two of its names, a product of a name and another sub's member one instance down, and one of the two members another sub is given | 9 |
| pairs (`same.rs`) | a sub and a structure value; an inline and a wrapped constructor; an argument, a guard and an owner's read, each in place and named by a `let`; members in another order; an argument a path from further out replaces and none written, for the instance that writes it and for the one above | 8 pairs |

## Shown to fail

Each variant was applied to the source as a scratch change on the branch that added the check, based on main `82114923d2`, and the gate was run (`cargo test -p reify-eval-instances --test counts_pass`); the tracked files were clean before and after each. The last sweep, of all eleven (the ten rows below that must fail, and the one after the table that must not), is `final.out` beside the script; only formatting and a type alias of the test code changed between it and the landing. The script that applies them is kept outside the repository: `/home/leo/.claude/spawn-briefs/reify-formal-verification/t6-counts-pass/scratch-breaks/run.py` (`COUNTS_PASS_WORKTREE=<worktree> run.py <name>|all`; exact string replacements, refused when one has drifted, a 20-minute limit that kills the process group, restore on exit). A row names every test that failed and what it printed first.

`places-not-through-solves` was added by #13060 and run on its branch, based on main `d3a971af48c` with #13048's queued work, with #13060's fix to `relation.rs` in. It was run from a copy of the script with its one entry added, because a task cannot write outside its repository; the script beside `final.out` does not hold it yet. Its entry is one exact replacement in `gap_places.rs`: in `places`, a table unknown's place takes `ordered(&sources, order)` for its sources, not `ordered(&closures.through_solves(frame.instance, &sources), order)`. With it, `gate::what_ties_unknowns` alone failed, on the sixth `ties` design (its row below), and the binary's other eleven tests passed.

`handed-source-feeds-nothing` was added by #12087 with the three claim designs of the `argument` family, and run on its branch, based on main `2a887099db0` with #13079's and #13060's queued work. It was applied by hand, as a scratch change restored before the commit (the tree clean after), and not through the script: the script beside `final.out` lives outside the repository, and a task cannot write there. Its one exact replacement is in `affect_closures.rs`: `for path in self.forms.handed_of(definition) {` becomes `for path in self.forms.handed_of(definition).iter().take(0) {`, so a value handed into a definition by path feeds nothing below it (the line as #13149 left it; it read `self.handed_of(definition)` before). With it, `gate::through_an_argument_down_to_a_member` alone failed, on the three claim designs (its row below), and the binary's other twelve tests passed. On 2026-12-29, on #13149's branch, that test failed on the three and on the design #13149 adds, and `gate::the_same_however_written` on the pair one level up, both of whose sides hand the leaf a value by path.

`replaced-argument-kept` and `replaced-argument-takes-its-target` were added by #13149 with its two pairs and its `argument` design, and run on its branch, based on main `29200d86c70`, each as a scratch change restored before the commit (the tree clean after), and not through the script, for the reason above. Their exact replacements:

- `replaced-argument-kept`, in `argument_holding.rs`, in `decides_nothing`: `held_first(outer, own) && !own_argument_holds(outer, own, argument)` becomes `false && held_first(outer, own) && !own_argument_holds(outer, own, argument)`, so no argument is ever replaced.
- `replaced-argument-takes-its-target`, in `affect_closures.rs`: `for path in self.forms.handed_of(definition) {` becomes `for path in self.forms.handed_of(definition).iter().filter(|path| self.forms.handed_in(form).guarded(path).is_none()) {`, so a path that replaces an argument feeds nothing in its place.

`writer-read-by-its-first-step`, `value-read-takes-no-inputs` and `forall-element-read-at-no-entry` were added by #13156 with its four `argument` and three `ties` designs, and run on its branch, based on main `449799afbd8`, each as a scratch change restored before the commit (the tree clean after), and not through the script, for the reason above. The first and the last are how the pass read before #13156, for a read in braces and for a forall block. Their exact replacements:

- `writer-read-by-its-first-step`: in `affect_sources.rs`, in `FromWriter::follow`, `if !inner.is_empty() || self.whole {` becomes `if false {`, so a read of the writer never goes into a sub or an entry, and `self.leaf.t` is named `leaf`, which is affected only by what can affect whether it is there.
- `value-read-takes-no-inputs`: in `affect_closures.rs`, in `classified`, `return self.value_sources(form)` becomes `return Sources::new()`, so an instance read as a value is affected by nothing it is given.
- `forall-element-read-at-no-entry`: in `affect_sources.rs`, in `element_places`, `.take(0)` is put before `.map(|entry| (root.clone(), entry.key.steps()))`, so a forall block reads no entry of its keyed collection, only which entries there are.

A pass that names a read of the writer too widely is not seen here, since it lists more and never less. Scenarios of `tests/corpus_runner/braces_reads_scenarios.rs` see that: a constraint on `leaf.v`, or a forall block on `e.v`, that turns down a value given to `leaf.t` or `e.t`.

The two designs with a forall block were judged on nothing at first: the trials (`trials.rs`) asked a block's elements by index alone, and a block over a keyed collection holds them by key. They now ask by each key of the instances visited too.

On the same tree #13060 re-ran the other eleven variants from that copy (`all`). Seven still fail, and `members-of-an-instance-are-one-place` still passes. `stops-at-instance-boundary` now also breaks the sixth `ties` design, and it and `walk-stays-at-the-owner` also fail `judge::a_decision_between_listed_values_is_judged_at_its_own_trial`. `term-reads-left-out` breaks 5 of the 6 `ties` designs: under it the sixth design's term varies in no trial. **Three rows below no longer fail**: `terms-tie-nothing`, `constraints-tie-nothing` and `terms-below-tie-nothing`. Under each, every design its row names still has its two unknowns in two groups (`[[0], [1]]`) beside a term both vary, but both unknowns answer "cycle", which the third duty allows, so every test passes. They passed in the same way with the test code of #13060's base (its `relation.rs` and `ties.rs` before the change), so the change is not #13060's.

| Broken variant | Caught by |
|---|---|
| `let-not-looked-through`: `affect_closures.rs`, a member's value closure takes what its unit reads only for a parameter or an unknown, so a `let` is affected by nothing | expression (2 of 5: `x <= 15mm` over `let x = u * 2` is satisfied at 5 mm and violated at 10 mm, and not counted), existence (1 of 8, the guard through a `let`), inner unknown (1 of 2), gaps (2 of 3: the element read past a count, the division named by a `let`), and the pairs (6 of 6 break; 3 differ, the `let` form counting nothing) |
| `guard-condition-ignored`: neither a member's presence nor a guarded constraint reads its guards | existence (5 of 8: `k >= 4mm` under `where u > 7mm` is absent at 5 mm and violated at 10 mm, and not counted; the boolean guard, the guarded sub, the guard through a `let` and the fan two levels down) and the pairs (2 of 6) |
| `stops-at-instance-boundary`: an argument written for a sub or a made instance carries nothing into it | argument (8 of 9, all but the writer's name read in braces; the harm too: decided at 40 mm where `Asm.d/constraint[0]` is violated), function (the wrapped constructor), inner unknown (2 of 2), existence (the guard two levels down), ties (the product term inside an instance below), and the pairs. On 2026-12-26 also ties' sixth design and `judge::a_decision_between_listed_values_is_judged_at_its_own_trial` (above) |
| `wrapped-constructor-read-whole`: `made_reads.rs`, a constructor behind a named function is not read through | the pairs alone: the wrapped form counts `d.w >= 2mm` and the plate's own `w >= 2mm` beside what the inline form counts. Cover cannot see it: it lists more, not less |
| `element-place-reads-no-count`: an element read by index is affected by nothing | gaps: the gap starts at `LetForm.xs[3]`, absent at n = 3 and present at n = 4, which the relation says `n` cannot affect |
| `term-reads-left-out`: a term is affected by its guards only | ties (5 of 5), cover of terms and groups. On 2026-12-26, 5 of 6 (above) |
| `terms-tie-nothing`: `problem_relations/groups.rs`, a term of an objective links no unknowns | ties: `rail * post` and `minimize both` leave `rail` and `post` in two groups. Not caught on 2026-12-26 (above) |
| `constraints-tie-nothing`: `problem_relations/groups.rs`, a constraint links no unknowns | ties alone (the product term of an objective inside an instance below). The designs where two unknowns share a constraint are not caught: with the groups split, each solve needs the other's answer and both answer "cycle", which the third duty allows. Not caught on 2026-12-26 (above): the product term's design now answers "cycle" too |
| `terms-below-tie-nothing`: `affect_closures.rs`, an objective's terms are no link of the tie classes its definition gives the instance holding it | ties: the product term inside `Asm.p`. Not caught on 2026-12-26 (above) |
| `places-not-through-solves`: `gap_places.rs`, a place's sources are not extended by what each of the table's unknowns' solve is given, so `Beam`'s place `k` names no input | ties alone (1 of 6): "cover: term 0 of objective 0 of `Asm.a` is not used for `n`, but at n = 3 it is 0 m and at n = 6 it is 0.02 m". The other seven gate tests pass |
| `handed-source-feeds-nothing`: `affect_closures.rs`, a value handed into a definition by path feeds nothing of what the definition gives the sub the path passes through, so a claim stops at the first instance below its writer | argument (3 of 12, the three claims): "cover: `Top/constraint[0]` is not counted for `u`, but at u = 10mm it is Satisfied and at u = 40mm it is Violated" first, then `Top.m.leaf/constraint[0]`; through two levels, `Root.top.m.leaf/constraint[0]`; through the guarded sub, `Top.m.leaf/constraint[0]`. The other gate tests pass |
| `replaced-argument-kept`: `argument_holding.rs`, an argument a path from further out replaces feeds what it fed | the pairs alone (2 of 8, #13149's two): "`u` counts [Top.m.leaf/constraint[0], Top.m/constraint[0], Top.m/constraint[1]] on the left and [Top.m/constraint[0]] on the right" first; one level up, `u` counts the leaf's constraint too, and the groups are `[[0, 1]]` on the left and `[[0], [1]]` on the right. Cover cannot see it: it lists more, not less |
| `replaced-argument-takes-its-target`: `affect_closures.rs`, a path that replaces an argument feeds nothing in its place | argument (2 of 13: the value by path over an argument an inner definition writes, and the claim through two levels over the inner writer's own): "cover: `Root.top.m.leaf/constraint[0]` is not counted for `u`, but at u = 10mm it is Satisfied and at u = 40mm it is Violated" first; and the pair one level up, by cover (`Top.m.leaf/constraint[0]` is not counted for `v`) and by the difference |
| `writer-read-by-its-first-step`: `affect_sources.rs`, what braces read of their writer is named by the first step of its path, so `leaf` is affected only by what can affect whether it is there | argument (3 of 17: a sibling's member read in a sub's braces, "cover: `Asm.d/braces/constraint[0]` is not counted for `u`, but at u = 10mm it is Satisfied and at u = 40mm it is Violated"; a sibling read as a value there; and the forall block in a sub's braces) and ties (2 of 9: the product term one instance down, and the sibling's member beside another of it: "cover: term 0 of objective 0 of `Asm.p` is not used for `post`, but at rail = 5mm, post = 5mm it is 0.005 m and at rail = 5mm, post = 10mm it is 0.01 m") |
| `value-read-takes-no-inputs`: `affect_closures.rs`, an instance read as a value is affected by nothing it is given | argument alone (1 of 17, a sibling read as a value in a sub's braces): "cover: `Asm.d/braces/constraint[0]` is not counted for `u`, but at u = 10mm it is Satisfied and at u = 40mm it is Violated" |
| `forall-element-read-at-no-entry`: `affect_sources.rs`, a forall block reads which entries its keyed collection has, and none of them | argument alone (2 of 17, the two forall blocks over a keyed collection): "cover: `Asm/constraint[0]["a"]` is not counted for `u`, but at u = 10mm it is Satisfied and at u = 40mm it is Violated" |
| `walk-stays-at-the-owner`: `part_reach.rs`, the walk of a part never goes below the owner through inputs | argument (2 of 9), by the harm alone: "a part broken at the only value the owner allows" and "an owner one level below the root" are decided at 40 mm, where the plate's `t <= 30mm` is violated. The relation is unchanged, so cover passes. On 2026-12-26 also `judge::a_decision_between_listed_values_is_judged_at_its_own_trial` (above) |

**Lists too much, and must not fail:** `members-of-an-instance-are-one-place` (`affect_closures.rs::member_read`: reading one member of an instance below reads every parameter, so `self.d.w` and `self.d.t` are one place). Every test passed; the measure rose from 0 to 3 in the argument family and from 1 to 2 in the function family.

## Reading a failure

A failed family prints each broken design: its name, each broken duty, and its source written with `auto`. The source can be saved as a `.ri` file, with the values in the line, to replay.

- **"cover: `<constraint>` is not counted for `u`, but at u = A it is S and at u = B it is T"** is the property failing: the pass leaves out a constraint the unknown changes. Suspect the pass when the change under review touched it. Suspect the check when the two states are not what the design means: open both literal programs on a host and ask the constraint.
- **"a gap starts at `<place>`, which the relation says `u` cannot affect, but …"**: the place's own answer differs between the trials. Note the reading above: a gap that appears only because the unknown switches which branch reads a place does not make the place one it can affect.
- **"groups: `u` and `v` both vary …, and are in different groups"**, and neither answers "cycle": the third duty.
- **"harm: decided at …, where `<constraint>` … is violated"**: the reference accepted a candidate that breaks a constraint the trials show varying. With cover passing, the fault is in the crate's own reading (`part_reach`, `walk_part`, the reference's acceptance), not in the relation.
- **"the two ways differ"**: one way of writing counts more or less than the other. Where it lists more, cover still passes; this is the only duty that sees it.
- **"the map is wrong"**: the constraints the trials found on the left do not map to those on the right. That is a fault of the pair's map in `same.rs`, unless a change renamed a path on purpose.
- **"could not be judged"**: a literal program does not compile, the reference refuses its candidates, a host's core reported of itself, the owner's problem lists no unknown at a slot's path, or a problem below could not be read. That is no verdict on the pass. Fix the design, or report the crate fault it shows.
- **"could not be judged: the trial at the decision …"**, or **"… which the walk cannot write as a literal"**: the trial worked out at a decision between listed values could not be made, or the decided value has no literal the walk writes. Like the other trial faults, that is a fault of the design or of the crates, not a verdict on the pass.
- **"the walk left these counts at zero"**: no wrong answer, but the family no longer reaches what it is for. Find out why before touching `must_reach`.

**A finding stays a finding.** If the code on main breaks the property, do not weaken a design or a duty, and do not fix the pass in the same breath. Report the printed design, search the task store for its owner, and bring it to Leo. Where it contradicts a statement of `docs/solve-specification.md` or an expected answer of the corpus, the plan's section 6 says what to do. On 2026-12-21 main broke none of the three duties.

## Relation to the corpus runner's rows

The corpus runner compares hand-stated rows with the same relation: `counts` and `ties` rows (`tests/corpus_runner/relation_check.rs`, signal `counts_relation.rs`), `affected_by` and `gap` rows (`gap_check.rs`, `gap_relation.rs`). Each row pins one answer someone traced by hand, in both directions: a `not` list in a `counts` row fails a pass that lists too much. This check pins no answer. It derives what must be listed from trials, so it covers every combination it walks, holds only the one direction the property makes a duty, and measures the other. A change that makes the pass list more fails a corpus row and passes here, with the measure rising.

## Coverage record

Last confirmed on 2026-12-21 on the branch `task/11880-counts-pass-check`, based on main `82114923d2`: every gate and wider test passed, every count each family must reach above zero, and every variant above applied. On main, the sync commit is the merge that landed that branch, `git log -1 --format=%H --grep='^Merge task/11880-counts-pass-check' main`. The check describes:

| Crate | What |
|---|---|
| `reify-eval-source/src/can_affect.rs`, `affect_closures.rs`, `affect_forms.rs`, `affect_sources.rs`, `affects_by_handed.rs`, `argument_holding.rs`, `handed_in.rs`, `handed_paths.rs`, `hop_declarations.rs`, `argument_reads.rs`, `made_reads.rs`, `table_affects.rs`, `table_walk.rs`, `names.rs` | the pass: what each source reaches, member by member, through `let`s, guards, counts, arguments, made instances, named functions and solves |
| `reify-eval-source/src/objective_terms.rs`, `located_term.rs` | the terms of an objective and what affects each |
| `reify-eval-source/src/gap_places.rs` | where a gap can start, and what affects each place |
| `reify-eval-instances/src/affect.rs`, `problem_relations.rs`, `problem_relations/` | the relation each problem carries, and its groups |
| `reify-eval-instances/src/part_reach.rs`, `trial_walk.rs`, `cause_follow.rs` | the crate's own reading of the relation, by the harm alone |
| `reify-eval-solve/src/acceptance.rs` | which verdicts turn a candidate down, by the harm alone |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/11880-counts-pass-check' main)" -- crates/reify-eval-source/src/can_affect.rs crates/reify-eval-source/src/can_affect crates/reify-eval-source/src/affect_closures.rs crates/reify-eval-source/src/affect_forms.rs crates/reify-eval-source/src/affect_forms crates/reify-eval-source/src/affect_sources.rs crates/reify-eval-source/src/affects_by_handed.rs crates/reify-eval-source/src/argument_holding.rs crates/reify-eval-source/src/handed_in.rs crates/reify-eval-source/src/handed_paths.rs crates/reify-eval-source/src/hop_declarations.rs crates/reify-eval-source/src/argument_reads.rs crates/reify-eval-source/src/made_reads.rs crates/reify-eval-source/src/table_affects.rs crates/reify-eval-source/src/table_walk.rs crates/reify-eval-source/src/names.rs crates/reify-eval-source/src/objective_terms.rs crates/reify-eval-source/src/located_term.rs crates/reify-eval-source/src/gap_places.rs crates/reify-eval-source/src/gap_places crates/reify-eval-instances/src/affect.rs crates/reify-eval-instances/src/problem_relations.rs crates/reify-eval-instances/src/problem_relations crates/reify-eval-instances/src/part_reach.rs crates/reify-eval-instances/src/part_reach crates/reify-eval-instances/src/trial_walk.rs crates/reify-eval-instances/src/cause_follow.rs crates/reify-eval-solve/src/acceptance.rs
```

If it prints anything, read the diff against this record before trusting a pass. Move the sync commit forward only after you have confirmed, at the new commit, that the families still reach the code that changed: the check passes, every count is above zero, and for a change to a rule the variant for that rule above still fails. `/maintain-formal-verification-skill` does that as a pass of its own.

## When a change is intended

- **A new way for an unknown to reach a constraint** (a new kind of member, a new route of 5.3): add a design to the family for that way, or a family with its `must_reach` and a test in `gate.rs` and `wider.rs`. Write a variant of the pass that drops the route, show the design catches it, and add a row above.
- **Claims by path** (leaf ψ₄, #12087, the designs #11880's note of 2026-12-15 owed): the `argument` family holds an `auto` claimed by path through one and two levels of subs and through a guarded sub. A new way to write a claim gets its design there. A claimed unknown's slot path is its writer's site (`Top/auto[m.leaf.t]`).
- **A ruling changes what counts, or what two ways mean**: change the family's head comment and its designs together, and say in the commit which ruling.
- **A path is renumbered**: the maps of `same.rs` are where that lives.
- **Cost**: a design costs one fresh host per combination of its owner's values, plus one for the `auto` form. Keep the gate's designs to two values per unknown and three unknowns at most; put more values in the wider walk.

## Not covered

- **A claim through a sub whose guard an unknown of the claimer can affect** (the corpus's `TopG3`). The solve answers "not built yet", naming #11864 (specification 2.8), so the guarded sub's presence stays undetermined and its problem answers blocked, which the reader of the relation reports as a problem it could not read. The guarded-sub design's guard reads an argument its claimer writes, and holds in every trial.
- **An instance made inside a function value's body.** The instance plan gives it no path, so its constraints cannot be asked. The function-value design shows only that the unknown's own constraint is counted; that the made instance is reached whole is the corpus runner's (`counts_relation.rs`, written inline under esc-11834-1).
- **A `let` written before the `let` it reads.** `let y = x + 1mm` written before `let x = u * 2`, beside `constraint y <= 16mm`, is refused on main ("dimension mismatch in comparison: Real vs Scalar[m]", met on 2026-12-21). That is the known defect of task #6584, which `instances-same-meaning` holds as its known finding. So the member-order pair moves constraints, a sub and unknowns, and no such `let`. Once #6584 is settled, add that order to the pair.
- **"Reads directly"** (specification 1), which the default and the compile reports read: no family asks it.
- **The cover of places reaches only places a gap is seen to start at.** A place listed wrongly where no trial's gap starts is not judged.
- **A fault that changes both ways of a pair alike** is cover's to catch, not the pair's.
- **Two unknowns that share only a constraint** are held only to "one group, or both cycle" (the third duty). A pass that splits them is caught only where something other than that constraint makes the split visible (the `constraints-tie-nothing` row above).
- **Ports, connects, placements, purposes**: no design writes one. A keyed collection is written only under a forall block. A purpose is outside every solve's problem by ruling.
- **The core's evaluation of a trial** is trusted here; `eval-core-trial-truth` checks it. **What the reference chooses** among fitting candidates is not judged: only that what it decides violates nothing that varies.
