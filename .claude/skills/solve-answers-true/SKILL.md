---
name: solve-answers-true
description: "Check a change to how a solve answers for an `auto` (docs/prds/solve-on-the-core.md 5.4, 5.5, 5.7; the reference solver of crates/reify-eval-solve) against the solve specification written a second time: for every small design of the walk's families, every order of candidates and every order of requests, each answer the reference gives for an unknown (decided, no value fits, not unique, a reason its objectives give, none found, a failure) is true of the listed problem as Parts 1 and 2 of docs/solve-specification.md define it; a decided value fits and no listed candidate beats it; an inner instance under an outer trial answers as it does given that value as a literal; and no answer changes with the order. Use when a change touches crates/reify-eval-solve/src (solve.rs, before_first_trial.rs, parts.rs, trials.rs, acceptance.rs, closeness.rs, ranks.rs, stretch.rs, answers.rs, best_points.rs, last_trial.rs, reference.rs, reference_candidates.rs, decision.rs, planning.rs, stated_tolerance.rs), the walk under a trial in crates/reify-eval-instances/src (trial_walk.rs, part_reach.rs, cause_follow.rs, before_trial.rs, group_links.rs, decision.rs, solve_reason.rs, unknown.rs), or crates/reify-eval-instances/tests/solve_answers/; when that test fails; when a search (leaves κ₂, λ, μ, ξ of the solve plan) is to be checked against the reference; or when asked whether a solved value can violate a constraint of its own instance, or whether \"no value fits\" or \"not unique\" can be reported where it is false. NOT for: which constraints count for an unknown (counts-pass-against-trials), a part's flat problem and its bounds (flat-problem-against-trials), whether the engine works a trial out right (eval-core-trial-truth), whether two ways of writing a design answer alike (instances-same-meaning), or the old engine (crates/reify-eval)."
---

# Each answer a solve gives for an `auto` is true of the problem

**The property.** A design writes `auto` for a value a solve must decide; such a value is an *unknown*, and the instance whose definition's text holds the `auto` is its *owner*. `docs/solve-specification.md` ("the specification") says what the right answer is. The *reference solver* (`crates/reify-eval-solve`) carries that definition out over finite lists of candidate values, and every later search is checked against it. For every design the walk writes, under every order of candidates and of requests it runs, the reference owes eight duties:

1. **True of the problem.** Each unknown's answer is the one Parts 1 and 2 of the specification give for its part of the listed problem: decided with that value; "no value fits"; "not unique"; "objectives conflict" or "objective undetermined" with that rank; "none found" where the default's stretch has no end among the listed values, where its midpoint does not fit, or where a trial shows nothing; a solve's own failure where the specification gives one. The tolerance the solver states for a real value is the one Part 3 gives.
2. **The harm, directly.** Where every unknown of a part is decided, the design with exactly those values written as literals fits (Part 3, C1), no listed candidate that fits is better than it (Part 4's refutation of C3), and in the solver's own final state each constraint that counts for the part is in the state that literal form shows. This duty does not use the expected answer.
3. **Tried whole.** Asking the constraints that count, after the decisions, runs no body of a kind the solve ran: the final state finds what the last trial worked out (catalogue S2; the plan's 5.5, step 6).
4. **One decider.** The owner's planning node holds each present unknown in exactly one group; its decision node, its entry in the solve's answer and its cell agree; an absent unknown has no decision (catalogue S4).
5. **Nesting.** Where every unknown above a level is decided, that level's unknowns answer as they do in the program with those decided values written as literals (specification 2.4; Part 3, C6).
6. **Order.** Every order of candidates and of requests gives each unknown the same class of answer and the same value (Part 3, C5, the part that needs no search).
7. **Parts.** The parts the solve records are the parts specification 1, "Part", forms.
8. **Quiet.** No host's core reported of itself.

It is the first pass of statement T6 of the model-checking catalogue (`/home/leo/.claude/spawn-briefs/reify-model-checking-properties/catalogue.md`: "each `auto` is one decision, made where it is written, by exactly the constraints that bear"), gate #11881, on the reference solver alone. The second pass, on the searches, is gate #10955.

**The harm when it breaks.** A solved value violates a constraint of its own instance, or a design reports "no value fits" or "not unique" where that is false, and every later search is checked against the fault.

**The tool, and why.** A bounded exhaustive walk on the real crates through their public interface, as a Rust integration test. The faults it looks for live in the solver's code (an answer assembled from two trials, an inner "none found" counted as a turning down), so a hand model would check the model and not the code, and no verifier runs on this code. It is one `cargo test`.

## What the walk found on main

On 2026-12-26, on main `1023907d0df`, the gate's 82 cases passed and eight further cases disagreed. One of them, "two different nothings", was a fault of the reference that #13046 fixed (a failure inside now outranks a "none found" inside, reading 2, whatever order the trials ran in), and it moved into the gate's `shows_nothing` family. A second, "an objective under a guard that is always false" (`minimize x * y where on` in a sub whose `on` is false, `x` and `y` fed by the owner's `a` and `b`), was a fault of the reference that #13048 fixed: the reference put `a` and `b` in one part, so `a`, which has no value that fits, took `b`'s value away. An objective term under a guard read false before the first trial now ties nothing, in the owner and in a sub reached only through inputs (1, "Link", ruled 2026-12-10). It moved into the gate's `ranks` family. A third, "a term below used through an inner solve", was a gap in this check's own evidence, not a fault of the reference, and #13060 closed it. `Beam` decides its own `k` from `len` and writes `minimize k`; `Asm` owns `len`. The reading of the relation this check shares with the sibling check (`../counts_pass/relation.rs`, `Relations::uses_term`) now follows an unknown through an input to the answer of an inner unknown a term reads, as `part_reach` does. So the judge sees that term used and expects the reference's 40 mm by most room, as the corpus entry `solve-default/default-where-an-objective-leaves-part-of-a-stretch` pins. The case moved into the gate's `default` family, and #13060 added to the sibling check a design that takes the same route, which the `shared` family judges too. So the gate's 86 cases pass and five further cases disagree. Each of the five is kept whole in `families/disputed.rs` and walked by its own `#[ignore]`d test in `disputed.rs`, which cites its owner. Run with `--ignored`, each fails; that is how to see one.

One is a fault of the reference, with its fix task:

| Test | What happens, in the design's words | Task |
|---|---|---|
| `disputed::a_middle_tried_for_fit_alone_loses_to_a_listed_value` | `x` over −1, 0, 2, 3 mm with `0mm <= x <= 2mm` and an `==` that 0 and 2 mm meet exactly. The default takes the midpoint 1 mm, which misses that `==` by half its tolerance, tries it for fit only, and decides it. Against 2.2, "First" (ruled "As close as possible"): 0 and 2 mm are better, so the answer is not unique. Duty 2 refutes it without the expected answer. | #13047 |

Four are places where the reference and this check's reading of the text part ways, on a sentence the specification marks PROPOSED or does not state. Gate θ₁ (#11844) brings them to Leo:

| Test | The two answers |
|---|---|
| `disputed::an_inner_none_found_the_outer_unknown_cannot_affect` | An outer constraint reads an inner unknown whose solve answers "none found" whatever the outer value. The reference leaves the constraint out (2.1's first bullet, ruled "Decide from the rest") and answers the outer unknown "not unique". The definition takes the trial to show nothing (2.1 PROPOSED; Part 3, C4) and answers "none found". The plan's 5.5 "As built" states the second. |
| `disputed::a_lone_fitting_value_at_the_end_of_its_list` | Of 1, 5 and 9 mm only 1 mm fits `0mm <= x <= 3mm`. The reference keeps 1 mm decided, recorded as pinned though no `==` pins it. The definition gives it to the default, whose stretch reaches the first listed value: "none found", no bound, which is also what the plan's decision D15 says of "a run of fitting values that reaches the first or last listed value". 22 of the sibling check's 37 designs meet this at their own two-value lists. |
| `disputed::two_lone_fitting_reals_in_one_part` | `a` and `b` each have one listed value that fits by inequalities alone. The reference decides both as listed. The definition leaves both to the default: several tied real unknowns, "not built yet" (2.2, "Third"). |
| `disputed::an_equality_ends_a_stretch` | `t == 0mm where t > 11mm` beside `3mm <= t <= 12mm`. The reference's finder judges the `==` while halving, so the stretch ends at 11 mm and `t` is 7 mm; 2.2 says an `==` never ends a stretch, which gives 7.5 mm. The plan records this (5.7, "Where the finder differs from 2.2's stretch"). |

Two more things were measured and are no broken duty:

- **A failure named differently.** Where an inner solve fails for a cause the outer unknown cannot affect, 2.1's ruled "Blocked" gives the outer solve the failure "blocked" and Part 3's C4 gives it "the same failure" as the inner one. The definition takes the first and the reference the second. Duty 1 accepts "blocked" or the failure the inner solve answered in the evidence, and nothing else, and the walk counts and prints the difference (`failures named differently`; one case in `shows_nothing`).
- **A term is not found after the solve.** The last trial reads the constraints that count and no term, so a member that only an objective reads is worked out again when the final state first asks for it. That is a cost and no answer, and it is why duty 3 asks only the counting constraints.

The definition's own readings of the text, 28 of them, and four places where the text contradicts itself, are in `readings.md` beside this file. They go to gate θ₁ with the specification.

## Run it

```
cargo test -p reify-eval-instances --test solve_answers -- --nocapture
```

Eleven gate tests, one per family (`gate::…`), and the 80 unit tests of the definition (`definition::…`); the binary also runs the unit tests of the sibling modules it shares by `#[path]`. On 2026-12-26, at a load average of about 90 on 32 cores, the test binary alone took 97 CPU-seconds (42 s of wall time) in the dev profile: 1,921 fresh hosts and 930 runs of the solver. Since #13046 released "two different nothings" into the gate and #13048 released "an objective under a guard that is always false", it makes 2,026 fresh hosts and 1,000 runs of the solver. Since #13060 released "a term below used through an inner solve" into the gate's `default` family and added a sibling design to `shared`, it makes 2,077 fresh hosts and 1,012 runs of the solver. `cargo` is the trampoline on PATH (`CLAUDE.md`, "Canonical build path"). `--nocapture` prints one line per case with what it reached, then a total per family; a failing test prints every broken duty with the case's source written with `auto` and its lists.

The **disputed cases** are five `#[ignore]`d tests, `disputed::…`. Nothing runs them: they are outside the offline lane's atom. To see one fail:

```
cargo test -p reify-eval-instances --test solve_answers -- --ignored --nocapture disputed::
```

The **wider walk** is sixteen `#[ignore]`d tests, `wider::…`: every case as written under every order of candidates with every order of requests (the full product up to 120 orders of candidates; past that every order of candidates with the first order of requests, up to 1,296; past that the gate's orders; the totals line prints how many cases took each step), and again with each list widened, under the gate's orders. The offline deep-test lane runs them in release after merges: they are the fifteenth atom of its heavy filterset (`scripts/heavy-test-filter-lib.sh`, with the matching ceiling block in `.config/nextest.toml`; DA6 of `docs/prds/offline-deep-test-lane.md` has the measured margin). Run them by hand for a change you want checked harder:

```
cargo test --release -p reify-eval-instances --test solve_answers -- --ignored --nocapture wider::
```

In release on 2026-12-26, each alone, at a load average of 78 to 187, they took 6.3 to 54.0 CPU-seconds and at most 107 s of wall time each (429 CPU-seconds together), against the heavy tier's 720 s floor. The three nearest the 60 CPU-second mark this check keeps are `three_unknowns`, `nesting_two_levels` and `nesting_what_the_inner_solve_answers`. With the seventh `shows_nothing` case (#13046), `trials_that_show_nothing` alone took 36.9 CPU-seconds and 50.6 s of wall time in release on 2026-12-26, at a load average of about 105: still not among the three nearest. With the tenth `ranks` case (#13048), `ranks` alone took 24.3 CPU-seconds and 49.2 s of wall time in release on 2026-12-26, at a load average of about 98: not among the three nearest either. With a sixth case in the `default` family's `bounds` (#13060), `the_default_bounds` alone took 14.3 CPU-seconds and 14.4 s of wall time in release on 2026-12-26, at a load average of about 25. With the sibling check's 37th design, `the_sibling_s_designs` alone took 10.8 CPU-seconds and 10.9 s of wall time, at about 23. A first run of each, earlier that evening on a busier host, took 24.9 and 19.2 CPU-seconds. Neither is among the three nearest, which are unchanged.

## What it does

Code: `crates/reify-eval-instances/tests/solve_answers/`.

A **case** (`case.rs`) is one design written once, with a slot for every unknown at every level and the values listed for each. A *level* is an owner; a *context* of a level is one literal for every slot of the levels above it. From a case the walk derives, for each level in each context, the programs it runs. A case also states what cannot be read from the engine without reading the solver: which constraints are `==` constraints; the top owner's objective with its terms; the writer of an objective held by a sub; and which constraints or objectives have a guard that reads no unknown.

**The judge's evidence comes from the engine, never from the solver** (`evidence/`). For each combination of the level's listed values, a fresh host is given the source with a literal in each of the level's slots, and asked: each constraint's verdict; where an undetermined verdict's gap starts and where a failure starts (`Host::gap`, `Host::blocked_by`); what an inner unknown at such a place answered; each `==`'s miss (`Host::measure`); each term's value. From the design written with `auto` it reads only what the compiler pass says: which constraints count for which unknown, which places a part can affect, which terms it uses (`../counts_pass/relation.rs`, shared by `#[path]`). An unknown below the level stays `auto` in these hosts and is solved there by the reference; the walk judges that inner level too, in that same context.

**What is right comes from the specification written a second time** (`definition/`): parts (specification 1), what a trial shows (2.1), the three comparisons (2.2) and each unknown's answer (2.3), as pure functions over that evidence. It was written from the specification alone by an author who read nothing of `reify-eval-solve`, then read against the text by an outside critic. Each function cites its sentence. Where the text does not settle what to write, the reading taken is in `readings.md`.

**The solver under test** (`solver.rs`) is the design written with `auto` on a fresh host, its lists in one order (`orders.rs`), asked a sequence of paths first. It records each unknown's decision node, cell and entry in its solve's answer, each owner's planning node, and the body runs before and after the counting constraints are asked. `solver.rs` is the only file that knows the solver under test is the reference.

**The walk** (`walk.rs`, `duties/`) judges each level in each context: evidence, the definition's answer for each part, then the duties against each run. In the gate a case runs the sum of orders: each candidate order (as listed, every list reversed, every list rotated by one, every second list reversed) with the first request order, then each further request order with the candidates as listed. The request orders are each unknown's decision first, in every permutation of up to three unknowns; the owner's summary first; a counting constraint first. A case flagged for every order runs every permutation of every list in that sum; the wider walk runs the product.

| Duty | What is compared | With what |
|---|---|---|
| 1 true of the problem | each unknown's decision node and cell; `reify_eval_solve::stated_tolerance` of each real value compared | `definition::answer::answer` for its part; `tolerance.rs`, the check's own writing of Part 3, "Real values" |
| 2 the harm | the decided values of a part decided whole; each counting constraint's state in the solver's final state | the literal-form host at exactly those values, by `definition::fits` and `comparisons::as_good` against the listed candidates that fit; each constraint's state in that literal form |
| 3 tried whole | body runs while the counting constraints are asked after the decisions | none of a kind `instances.*` that ran while the decisions were asked |
| 4 one decider | planning node, decision node, the group's solve (its entry, or its failure), the cell | each other; an absent unknown's decision node and cell both absent |
| 5 nesting | a level's answers in the all-`auto` program | its answers in the program of the context the outer decisions name |
| 6 order | each run's kind of answer (with a rank's number and the kind of stop) and value | the first run's |
| 7 parts | `SolveAnswer.parts`, group by group | the definition's parts; no part twice, no unknown in two, no step that is no present unknown |
| 8 quiet | `Host::take_reports` | empty |

Each family names the counts its walk must keep above zero (`families/mod.rs`, `reach.rs`), each pinning what its head comment claims: a decided answer, a "no value fits", a "not unique"; an inner "none found" met, an inner failure met; a level of several parts; a nesting comparison that ran; a value the default gave between listed ones, "no bound", "stretch broken", "most room"; "objectives conflict", "objective undetermined", a part answered in two ranks; several tied real unknowns; an absent unknown beside decided ones; a constraint left out; two fitting candidates that differ in closeness. A family whose cases stop reaching what it is about fails.

## The families

The normative copy is the head comment of each module of `families/`. Lists hold three to six values.

| Family | What its cases show | Cases |
|---|---|---|
| `seeds` | the plumbing: one integer; two integers fitting as (0, 1) and (1, 0); an inner unknown decided from the outer one; an owner's objective | 4 |
| `one_unknown` | none, one and several values fit; a boolean; a length an `==` pins; a violated constraint the unknown cannot affect leaves its value | 7 |
| `two_unknowns` | fitting only as (0, 1) and (1, 0), so nothing may be assembled from two trials; one decided and one not unique; two parts of which one has no value; a link absent under a fixed guard | 7 |
| `three_unknowns` | a chain; the group's first unknown absent under a false guard, the other two still decided; lists of different lengths; a group of three in two parts | 6 |
| `left_out` | a constraint that cannot be evaluated for a missing parameter is left out; a candidate that itself makes one undetermined is turned down (an element past a count, a division by zero); a left-out constraint still ties; a link whose guard an unknown controls still ties | 5 |
| `nesting` | an inner solve under each outer candidate, judged in every context; an inner instance with no answer whatever it is given; an inner "not unique" under one outer candidate; two levels; an `auto` written as a sub's argument; two subs of one definition | 8 |
| `shows_nothing` | an inner "none found" under one outer candidate, and under every one; an inner failure; a candidate turned down beside an inner "none found"; an inner "none found" nothing reads; an inner "none found" under one candidate and an inner failure under another | 7 |
| `closeness` | an integer that feeds a length `==` met within tolerance at several values and exactly at one; the same before an objective; two `==`, largest miss first; through a `let`; an integer `==` is exact | 5 |
| `ranks` | minimize and maximize; a sum taken term by term; a product ties; the user's objective before the used part's; an earlier sum a millionth of a millimetre better decides alone; a conflict after an earlier rank decided one unknown; an objective undetermined; a braces objective ranks as its writer's; two walls of one rank; an objective under a guard that is always false ties nothing | 10 |
| `default` | the midpoint of the widest stretch (7.5, 8, 8.5 mm of the specification's shown answers); a `!=` ends a stretch; two widest stretches; a run that reaches the last listed value; a `!=` at the midpoint that no listed value shows (stretch broken); an objective through a solve below that leaves part of a stretch (most room, 40 mm); the same with `Beam`'s own objective, used for `len` only through `k`'s solve (most room, 40 mm); an integer beside a real; a real an objective reads directly; two roots of an `==`; two real unknowns left to the default | 13 |
| `shared` | 14 of the sibling check's 37 designs (`../counts_pass/families/`) at their own lists; the wider walk judges 28 of them widened | 14 |

## Shown to fail

Each variant was applied to the product code as a scratch change on the branch that added the check, based on main `1023907d0df`, and the gate was run (`cargo test -p reify-eval-instances --test solve_answers -- --nocapture`); the tracked files were clean before and after each. The sweep of all 31, and the one pair, on the final code is `final.out` beside the script. The script that applies them is kept outside the repository: `/home/leo/.claude/spawn-briefs/reify-formal-verification/t6-reference-solver/scratch-breaks/run.py` (`SOLVE_ANSWERS_WORKTREE=<worktree> run.py <name>|all`, `a+b` for two together; exact string replacements, refused when one has drifted, a time limit that kills the process group, restore on exit). All files are under `crates/reify-eval-solve/src/` except `group_links.rs`, which is under `crates/reify-eval-instances/src/`. A row names the gate tests that failed and the duties that broke.

`absent-term-still-ties` was added by #13048 and run on its branch, based on main `00bd4549089`, together with `parts-not-split` again. It was run there from a copy of the script, because a task cannot write outside its repository. The script itself has held the entry since #13077, and it was run again with it on main `d965fc2fcab`: `gate::ranks` failed on true of the problem and parts, 7 of each. Its entry is one exact replacement in `group_links.rs`: at the head of `presence_of`'s body, the objectives read before the first trial are shadowed by an empty list (`let _ = objectives; let objectives: &[(ObjectiveAt, LinkPresence)] = &[];`).

The first seven are the wrong implementations gate #11881 named.

| Broken variant | Caught by |
|---|---|
| `trial-leaves-an-unknown-out`: `trials.rs`, a trial leaves the group's last present unknown out of what it supposes | seeds, two and three unknowns, left out, ranks, default, shared; true of the problem (the unknown answers the failure "cycle": its cell read the solve that was trying it), tried whole, one decider |
| `answer-assembled-from-two-trials`: `answers.rs`, each unknown takes its value from a different candidate left and is called decided | every family but left out; true of the problem (in seeds, two and three unknowns as "the solve reported a defect of its own": the last trial caught it), order, tried whole |
| `inner-none-found-turns-down`: `acceptance.rs`, an inner "none found" turns the candidate down | shows nothing; true of the problem: `u` decided 0 where the judge expects "none found", stopped as the inner solve was |
| `closeness-dropped`: `answers.rs`, every fitting candidate counts as closest on the `==`s | closeness; true of the problem (`n` not unique, expected decided 1), the harm |
| `last-trial-disagreement-ignored`: `last_trial.rs`, any judgement of the last trial counts as agreeing | **alone, nothing, and it must not: on a sound solve the last trial agrees.** With `answer-assembled-from-two-trials` (run as `answer-assembled-from-two-trials+last-trial-disagreement-ignored`): every family but left out; true of the problem, the harm (`a = 0, b = 0` decided, which the literal form turns down), order |
| `later-rank-within-a-tolerance`: `ranks.rs`, a later rank is handed the candidates within 1e-6 of the earlier rank's best sum | ranks ("an earlier sum a millionth of a millimetre better decides alone": `n` decided 1, expected 3); true of the problem, the harm |
| `stopped-rank-takes-settled-values`: `answers.rs`, a rank that cannot compare gives its reason to an unknown an earlier rank settled | ranks ("a conflict after an earlier rank decided one unknown": `a` "objectives conflict", expected decided 1); true of the problem |
| `first-fitting-wins`: `answers.rs`, the first fitting candidate is the only best one | every family but left out; true of the problem, the harm, order |
| `last-trial-skips-undecided-parts`: `last_trial.rs`, the last trial walks only parts decided whole | all eleven; tried whole alone (`instances.constraint` ran again after the decisions) |
| `last-trial-not-run`: `solve.rs`, no last trial | all eleven; tried whole alone, the same lines as the row above |
| `parts-not-split`: `parts.rs`, every present unknown of the group is one part | two and three unknowns, ranks; parts, true of the problem (`b` "no value fits", expected decided 1) |
| `absent-term-still-ties`: `group_links.rs`, every objective term's link is present, so an objective under a guard read false before the first trial still ties | ranks ("an objective under a guard that is always false": `b` "no value fits", expected decided 1); true of the problem, parts |
| `inner-not-unique-left-out`: `acceptance.rs`, an inner "not unique" is left out instead of turning the candidate down | nesting; true of the problem |
| `default-ends-not-halved`: `stretch.rs`, a stretch ends at its outermost fitting listed values | default; true of the problem |
| `unaffectable-gap-turns-down`: `acceptance.rs`, a gap the part cannot affect turns the candidate down | left out, shared; true of the problem (`n` "no value fits", expected decided 2) |
| `decision-node-takes-the-first`: `decision.rs`, a decision node passes on its group's first decision | seeds, two and three unknowns, ranks, default; one decider, true of the problem, the harm, tried whole |
| `absent-unknown-given-a-decision`: `decision.rs`, an unknown the result does not name gets the first decision | three unknowns; one decider alone |
| `inner-failure-named-by-candidate-order`: `solve.rs`, an inner failure is renamed when the first list runs backwards | shows nothing; order, true of the problem |
| `solve-result-differs-between-runs`: `solve.rs`, the body claims its result deterministic and every other run adds a rank record | all eleven; quiet (the core's debug mode reports the false claim) |
| `solve-keeps-its-first-answer`: `solve.rs`, a group's solve returns its first answer on that host whatever it is given later | seeds, nesting, shows nothing, default; true of the problem, order, the harm |
| `inner-reason-differs-under-an-auto-above`: `solve.rs` and `reference_candidates.rs`, under an `auto` above an inner "none found" says "no value fits" (artificial: written to reach duty 5) | shows nothing; true of the problem, nesting |
| `stated-tolerance-inflated`: `stated_tolerance.rs`, the tolerance of a length is one metre | one unknown, ranks, default, shows nothing, shared; true of the problem ("the tolerance of 0.002 m is 1.0; expected 1.0e-6, as Part 3 states it") |
| `decided-value-nudged`: `answers.rs`, a decided real value is given 0.8 micrometres below the value settled | one unknown, ranks, default, shows nothing, shared; the harm (a listed candidate that fits is better), true of the problem, tried whole |
| `shown-values-moved`: `answers.rs`, the two values shown for a real unknown left not unique are each one metre off | default; true of the problem (the shown values do not fit) |
| `inner-failure-renamed`: `acceptance.rs`, an inner solve's own failure is answered as another failure | shows nothing; true of the problem ("blocked" or a failure an inner solve answered, expected) |
| `parts-recorded-twice`: `solve.rs`, a solve records each part twice | all eleven; parts alone |
| `decision-node-names-another-failure`: `decision.rs`, the decision node answers "blocked" where its solve answered another failure | shows nothing, default; one decider, true of the problem |
| `midpoint-decided-though-it-does-not-fit`: `stretch.rs`, the default keeps a midpoint whose trial did not fit | default ("a `!=` at the middle of a stretch no listed value shows"); true of the problem (the last trial caught it: "the solve reported a defect of its own"), tried whole |
| `most-room-takes-the-first`: `stretch.rs`, "most room" takes the first value left | default (`len` decided 10 mm, expected 40 mm with most room); true of the problem |

Every duty and every gate family failed under at least one variant. Duty 5, nesting, broke only under the one artificial variant: a natural fault in an inner solve breaks duty 1 first. Duty 6, order, and duty 7, parts, each have a variant that breaks them alone or first; duty 3, tried whole, and duty 8, quiet, each have variants that break nothing else.

**Not caught, and why.** Each was run and every test passed:

- `trial-leaves-the-other-parts-out` (`trials.rs`: a trial supposes only its own part's unknowns, the other parts' are left out instead of supposed not assigned). A part's walk reads nothing of another part, so no answer changes.
- `last-trial-skips-decided-parts` (`last_trial.rs`: the last trial walks only a part with an undecided unknown). For a part decided whole a candidate's own trial has already worked out what the final state reads, so duty 3 sees nothing.
- `range-edge-sides-swapped` (`answers.rs`: a default's "none found" names the other edge). Which side has no bound is something a reason carries, which this check does not judge.

## Reading a failure

A failed family prints each broken duty as one message: the duty, the case, its level and context (`… / level Asm.a in context u = 1`), the orders, the unknown, what the solver said, what the judge expected, and the source written with `auto` with every list. The source and lists can be saved as a `.ri` file and a candidates list to replay.

- **"true of the problem: … the solver said X; the judge expected Y"**. Where it names a tolerance, the solver's `stated_tolerance` of a value is not the check's (`tolerance.rs`). Suspect the solver when the change under review touched it. Suspect the case when the evidence is not what the design means: print the level's evidence (`LevelEvidence` is `Debug`) and check each candidate's verdicts by reading the source. Suspect the definition only against a sentence of the specification, and then read `readings.md` first: a difference of reading is a question for Leo, not a fix.
- **"the solve reported a defect of its own"**: "none found" stopped by `LastTrialDisagrees`. The last trial did not accept what the part decided (the plan's 5.5, step 6). It is never right.
- **"the harm: … at which the literal-form host shows TurnedDown"**: a decided value that does not fit. **"the harm: a listed candidate that fits is better than the decided one"**: a decided value that fits and loses the `==` comparison or a rank to a listed candidate. A harm message that names a constraint's two states: the solver's final state shows that constraint otherwise than the literal form at the decided values does. None uses the expected answer, so none can be the definition's error in what is best; check the evidence at the decided values.
- **"tried whole: … ran again"**: the final state ran a body the solve ran. Either the last trial did not suppose what the cells then hold, or did not read what counts. Read the duty's doc (`duties/agreement.rs`) for the two narrowings before suspecting the measure.
- **"one decider"**: a planning node, a decision node, a solve's entry and a cell that do not agree.
- **"nesting"**, **"order"**: two runs that should answer alike and do not; the message names both.
- **"parts"**: the solve's parts are not the definition's. Where the case states a fixed guard, check that statement against the source first.
- **"could not be judged"**: the evidence could not be turned into the definition's data: a constraint of undetermined presence, a failure with no place, a decided inner unknown at a gap's start, a fixed guard stated for something that is there. That is no verdict on the solver. Write the case another way, or leave the shape out and list it under "Not covered".
- **"a link reaches two parts"**: a part's constraints show differently under another holding of the other parts' unknowns. That is a fault of the compiler pass's relation; run `counts-pass-against-trials`.
- **"failure named differently"** is printed, never broken: see "What the walk found on main".
- **"the walk left these counts at zero"**: no wrong answer, but the family no longer reaches what it is for. Find out why before touching `must_reach`.

**A finding stays a finding.** If the code breaks a duty, do not weaken a case, a duty or the definition, and do not fix the solver in the same breath. Classify it: the solver's answer is false of the problem; or the definition took one reading of a PROPOSED or unstated sentence and the solver another; or the definition is wrong against a ruled sentence. Search the task store for an owner. A fault gets a task and the case moves to `families/disputed.rs` with an `#[ignore]`d test in `disputed.rs` citing it. A difference of reading goes to Leo by the plan's section 6: it is never settled by editing the specification, a ruling, a corpus answer or the definition.

**To release a disputed case** once its owner has settled it: move the case's function from `families/disputed.rs` into the family it belongs to, delete its test in `disputed.rs` and its line in the head comment, run the gate and the wider walk, and update "What the walk found on main" and DA6 of `docs/prds/offline-deep-test-lane.md`, which counts the ignored tests.

## Coverage record

Last confirmed on 2026-12-26 on the branch `task/13048`, based on main `00bd4549089`: every gate and wider test passed, every count each family must reach above zero, and every disputed test failing for its stated reason. The variants for the rule that changed, `absent-term-still-ties` and `parts-not-split`, were applied to the final code and still fail. Every variant of "Shown to fail" was last applied together on the branch `task/11881-reference-solver-check`, based on main `1023907d0df`. On main, the sync commit is the merge that landed `task/13048`, `git log -1 --format=%H --grep='^Merge task/13048 into main' main`. The check describes:

| Crate | What |
|---|---|
| `reify-eval-solve/src/solve.rs`, `before_first_trial.rs`, `parts.rs` | the order of a solve's steps, what it reads before its first trial, its parts |
| `reify-eval-solve/src/trials.rs`, `last_trial.rs` | what a trial supposes, and the last trial |
| `reify-eval-solve/src/acceptance.rs` | what a trial shows of its candidate (specification 2.1) |
| `reify-eval-solve/src/closeness.rs`, `ranks.rs`, `stretch.rs`, `stated_tolerance.rs` | the three comparisons (2.2) |
| `reify-eval-solve/src/answers.rs`, `best_points.rs` | each unknown's answer (2.3), by its class and value |
| `reify-eval-solve/src/reference.rs`, `reference_candidates.rs` | the reference's proposals and its lists |
| `reify-eval-solve/src/decision.rs`, `planning.rs` | the decision node and the planning node, by duty 4 |
| `reify-eval-instances/src/trial_walk.rs`, `part_reach.rs`, `cause_follow.rs`, `before_trial.rs` | the walk under a trial and what is read before it, by the answers alone |
| `reify-eval-instances/src/group_links.rs` | what ties a group's unknowns into parts, read before the first trial, by duties 1 and 7 |
| `reify-eval-instances/src/decision.rs`, `solve_reason.rs`, `unknown.rs` | what a decision and a cell hold, by duties 1 and 4 |

To see whether the covered code moved since the sync commit:

```
git diff --stat "$(git log -1 --format=%H --grep='^Merge task/13048 into main' main)" -- crates/reify-eval-solve/src crates/reify-eval-instances/src/trial_walk.rs crates/reify-eval-instances/src/trial_walk crates/reify-eval-instances/src/part_reach.rs crates/reify-eval-instances/src/part_reach crates/reify-eval-instances/src/cause_follow.rs crates/reify-eval-instances/src/cause_follow crates/reify-eval-instances/src/before_trial.rs crates/reify-eval-instances/src/group_links.rs crates/reify-eval-instances/src/decision.rs crates/reify-eval-instances/src/solve_reason.rs crates/reify-eval-instances/src/unknown.rs docs/solve-specification.md
```

If it prints anything, read the diff against this record before trusting a pass. A change to `docs/solve-specification.md` is a change to what the definition must say: read `definition/` and `readings.md` against the new text. Move the sync commit forward only after you have confirmed, at the new commit, that the families still reach the code that changed: the check passes, every count is above zero, and for a change to a rule the variant for that rule under "Shown to fail" still fails. `/maintain-formal-verification-skill` does that as a pass of its own.

## When a change is intended

- **A ruling changes what is right** (gate θ₁ rules a PROPOSED sentence, or one of the readings): change the function of `definition/` that writes that sentence, its unit tests, the entry of `readings.md`, and the cases that turn on it, together, and say in the commit which ruling. Never change the definition to follow the solver.
- **A new answer or reason** (the closed list of the plan's 5.8 grows): add it to `definition::Answer` or `PartAnswer` with the sentence it writes, to duty 1's comparison (`duties/answers.rs`), and write a case that reaches it and a variant that gets it wrong.
- **A search is to be checked** (gate #10955, the second pass): `solver.rs` runs the solver under test; give it the search's host (its kinds, its settings, no lists) and keep the evidence and the definition as they are. A real search states a tolerance, so its decided values are compared within it, and "none found" beside a value that fits is allowed for a search where it is not for the reference: say so in duty 1 by the solver under test, not by loosening it for both.
- **A new family or case**: the smallest design that shows its shape, `Int` and `Bool` unknowns wherever the shape does not need a real one, three or four values a list in the gate. Give the family its `must_reach`, add its test to `gate.rs` and its cases to `wider.rs`, write a variant of the solver that breaks what it is for, show the case catches it, and add a row to "Shown to fail".
- **A list for a real unknown the default chooses** must bracket every stretch: a value that does not fit beyond each end (the plan's 5.6, step 1). A list that does not is one of the disputed questions, not a case.
- **Cost**: a level in a context costs one fresh host per combination of its listed values, one for the `auto` form, and one per run of the solver; the default's halving costs about a dozen more per end. Contexts multiply: a level below is judged once per combination of the levels above. Keep a wider test far inside the offline lane's 720 s floor: split it, do not raise the ceiling.

## Not covered

- **The second writing itself.** The check cannot judge whether `definition/` says what the specification says. A reader can, an outside critic did once, and gate θ₁ rules the text. `readings.md` lists every choice it made.
- **The compiler pass.** Which constraints count, what a part can affect, which terms it uses and what reads directly are read from the same relation by the solver and the judge. A fault there is invisible here; `counts-pass-against-trials` checks it.
- **The searches** (#11847 to #11851). Not built. This pass is on the reference alone.
- **The real line.** A real unknown is judged on its listed values and on values the default finds between two of them (the plan's decision D15, PROPOSED; specification Part 5, point 19). Not written: "just inside a strict bound" and "no bound on that side" for an objective (2.3), since among listed values an objective always has a best one; a limit that ends a stretch (Part 5, point 14); the rooms (#12086), which answer "not built yet".
- **What a reason carries.** Which constraints "no value fits" names, the best point, what settled a decided value (`settled_by`), a part's rank record, which side a "none found" says has no bound, and the report for a loop are not judged: the corpus runner's rows pin them. Duty 1 holds the kind of the answer and its value; for a "not unique" real unknown it holds that two values of the unknown's dimension are shown, more than the tolerance apart, each fitting when tried.
- **An unknown below with no slot.** An unknown below a level that a case leaves `auto` without a slot (`Case::below`: the two "two subs" cases of `nesting`, and the sibling's designs) is solved by the reference inside the literal-form hosts and is not judged at its own level. A fault in that inner solve that the evidence and the solver share is not seen. Nor is an inner solve at a value between listed ones, which the default's extra trials make.
- **Settling without a candidate.** Part 3, C4 lets a solve settle its answer without a candidate whose trial showed nothing where it can. Neither the reference nor the definition does: any such trial makes the part unsettled, and a solver that settled one would break duty 1.
- **Loops between solves** (2.5), **claims by path deeper than one sub** (2.8), **structure an unknown of the same solve controls** (#11864), **an unknown of undetermined presence**, **settings that stop a search** (5.10), **purposes, ports, connects, placements**: no case writes one. The corpus has entries for most.
- **A constraint of undetermined presence**, and **a decided inner unknown at the start of a gap**: the evidence cannot read them from outside, so such a case is "could not be judged".
- **An objective held below the owner that reads an unknown directly**: the evidence takes `read_directly_by` from the owner's relation only, so no case rests on it.
- **A rank's sum of three or more terms whose tie depends on the order of addition**, and **two stretches whose widths differ by less than twice the tolerance**: the definition and the reference each take a numerical policy the text does not give, and no case rests on either.
- **Edits.** Every host is fresh. A stale solve after an edit is `eval-core-store-validity`'s and `eval-core-snapshot-function`'s.
- **Duty 3 counts body runs by kind.** It sees a body of a kind `instances.*` run again, not which node ran; its two narrowings are in its doc. It sees the last trial's work only for a part with an undecided unknown: for a part decided whole, a candidate's own trial has already worked out what the final state needs, so a last trial that skipped such a part would pass.
- **A trial that leaves the other parts' unknowns out** of what it supposes changes no answer the walk can see: a part's walk reads nothing of another part.
- **Nine of the sibling's designs** (`shared.rs`, `LONE_AT_AN_END_WIDENED`) and the 23 left out of the gate at their own lists turn on the disputed questions of a lone fitting value at the end of a list.
- **The engine's evaluation of a literal-form program** is trusted here; `eval-core-trial-truth` and `instances-same-meaning` check it.
