# Reify evaluation core: ruled examples

**What this is.** The first layer of the specification of the evaluation core (crate `reify-eval-core`): the answers Leo has ruled on a design. It records his sitting of 2026-12-08 on task 11414, in which the existing tests that encode entries of `docs/prds/evaluation-core.counter-examples.md` were brought to him, and it lists the rulings he had made on a design before that. It also records the sitting of 2026-12-30 on task 11526 (section 9), in which the tests built since were brought. It is not part of the contract (`docs/evaluation-core-contract.md`) and changes none of its text.

**How to read it.** A ruled example is a test, or a stated part of one. The test is the executable form; this file says which of its answers Leo ratified. Section 1 has his rulings as he picked them. Section 2 says what each mark means and what ratifying freezes. Section 4 has one row per test.

**What it does not do.**

- It does not make a ruled example of anything it marks "not ratified".
- It is not kept in step with the tests by any check. It was made from the tests on main at `a8321735ed`. When it was committed, one of the 49 tests had changed on main since: `a_view_opener_that_took_in_nothing_of_the_outer_trial_answers_as_in_the_surrounding_state` (card A9), which is not ratified. The rows of cards E1 to H7 were made from the tests on main at `c91bb33e4b8`; section 9.6 says what had changed in the first 49 by then.
- The sessions that made it ran nothing. Sections 7 and 9.6 say who read what, and what nobody reviewed.

**Words.**

- **The core**: the new evaluation engine. **The contract**: `docs/evaluation-core-contract.md`. **An entry**: one of the 79 small designs of the counter-examples file, each meant to be a named test.
- **Node, place, snapshot, request, answer**: a node is one computation at one place; a snapshot is an immutable set of inputs; a request asks the core for the answers at some places; an answer is a value, a failure or "absent".
- **What-if, opener, solve, trial**: a what-if is what the contract calls a view, the state a node gets by supposing outcomes at some places and reading the rest of the design as it is. The node is its opener. A solve is an opener that tries candidate values for an unknown; each try is a trial.
- **Flag**: what a read through a what-if returns beside the answer: whether that answer depended on what was supposed.
- **A fresh core**: a new core handed the same snapshot, to compare.
- **The session**: the working session that prepared the sitting. Wording that is not a quotation is the session's.

## 1. Leo's rulings of 2026-12-08

Each ruling is Leo's choice among options put to him in a dialog. The option's label is quoted as he picked it. "What the option said" is the session's wording, not his.

### 1.1 Two solves that each need the other's unknown

The tests `mutually_dependent_solves_fail_as_one_cycle_whatever_the_demand_order` and `solves_coupled_through_arguments_are_a_plain_ring`. In the first, each side's solve picks the smallest u from 0 to 10 with u + (the other side's u) at least 10; 11 sets of values fit.

**Leo picked:** "(b) Also that all fail".

**What the option said:** As (a), and each place on the loop is ratified as answering a failure, with no word. This rules on these two designs that a loop on which 11 sets fit fails, which the record of that session leaves to task 10610. Option (a): Ratified: the answers are the same whichever place is asked first, and 5 and 5 after the edit.

**Session's note:** "that session" is the session of 2026-12-07 on solves that need each other, in which Leo ratified that the engine may answer "cycle" on a loop and that values, if answered, must be the only set that fits. No failure word is ratified in these two tests.

### 1.2 An opener whose own what-if reads it again

The tests `solve_reached_again_under_its_own_view_is_a_cycle_and_terminates` and the second part of `an_unassigned_unknown_inside_its_own_solve_never_reaches_the_solve`. The question asked whether the ruling of 2026-12-07 on loops reaches this case.

**Leo picked:** "(a) Yes, as for loops (Recommended)".

**What the option said:** Ratified: in card A4, once the constraint is edited to read the unknown, the solve answers 1. That each opener answers "cycle" is marked as the engine's (not ratified).

**Session's note:** card A4 is the first of the two tests. The contract's section 7.7 has "That includes a node reached again under a view it opened itself". By this pick, that such a node answers "cycle" is what the engine does and is not settled as meaning. That reading of the pick is the session's.

### 1.3 A request that runs out of its budget

The test `shared_exponential_tree_ends_by_paths_budget_not_node_budget`.

**Leo picked:** "(a) Split it (Recommended)".

**What the option said:** Ratified: each capped request ends with exactly one error carrying its cap; the first two resolved no more places than their caps; the small tree answers 256. Not ratified: the exact counts (10,000 places; 41 runs), and that no answer is told, which is marked as the engine's.

### 1.4 A what-if that supposes a place that does not take its opener's answer

Seven tests: `view_reports_which_answers_depended_on_substitution`, `a_substitution_under_an_absent_parent_answers_absent`, `inner_solve_with_outer_dependent_inputs_follows_each_outer_trial_without_cycle`, `element_solve_independent_of_the_count_answers_under_every_count_trial`, the second part of `absent_answers_are_indexed_with_their_ancestor_reads`, `stored_solve_is_not_found_when_a_rested_on_member_comes_to_depend_on_a_substituted_path` and `a_view_opener_that_took_in_nothing_of_the_outer_trial_answers_as_in_the_surrounding_state`.

**Leo's words when the question was first put:** "I'm leaning towards: The tightened requirement for solves (of 2026-12-07 ) applies to all kinds that use views. The behavior of the core when a kind violates that requirement is undefined. AIUI That would rule out all six? Can you see any undesirable consequences of ruling it this way?"

**When it was put again, Leo picked:** "Meaning only where kept (Recommended)".

**What the option said:** For every kind, a what-if may suppose only places that take its opener's answer. Meaning is defined only for a what-if that keeps this, and a design that breaks it is never a ruled example: none of the seven is ratified. What the engine does there stays as you ruled this morning: the same rule, and the same answers as a fresh engine in any order. The standing checks keep their footing.

**Session's note:** "this morning" is Leo's ruling of 2026-12-08 on escalation esc-10893-14, recorded in the contract's Part C as "One rule for every view". The options not picked were "Your lean: undefined" and "Ratify at the edge". The contract's requirement reads "A view supposes only places that read its opener"; on 2026-12-07 Leo had ruled "take its answer" for solves. The contract's text is not changed by this record. What "its answer" means for an opener that is not a solve is not said.

### 1.5 Tests of a checking instrument

The tests `two_places_check_catches_resource_minted_id_in_result` (card D4) and `order_check_detects_result_mutated_through_exclusive_resource` (card D5), and the assertions of four tests (cards C2 to C5) that the debug mode reports no disagreement.

**Leo picked:** "(a) Own mark, D4 protected (Recommended)".

**What the option said:** D4, D5 and the debug-mode rows of C2 to C5 are marked "an instrument's verdict" and not ratified; the other rows of C2 to C5 are marked as section 5 of the sitting document proposes. Weakening D4 counts as weakening the two-places check.

**Session's note:** on 2026-12-07 Leo kept "evaluating one declaration at two places" as one of three named checks no builder may weaken. "The sitting document" is the session's working paper, kept with its working files; what its section 5 proposed is what ruling 1.8 approved, and section 4 below carries it.

### 1.6 Where ruled examples are recorded

**Leo picked:** "(a) New file, with pointers (Recommended)".

**What the option said:** docs/evaluation-core-ruled-examples.md holds every ruled example: the five rulings you had already made on a design, and one row per test with its marks and your words. The record of 2026-12-07 and each entry that has a row gain one line pointing at it. No entry's text is changed; where an entry and its test differ, the row says how.

### 1.7 What ratifying freezes

**Leo picked:** "(a) The ratified answers (Recommended)".

**What the option said:** A ratified answer does not change without you: a value; "absent"; a failure as ratified; what the host is told when a budget ends a request, and that no more places than the cap were resolved; a property between runs; a ratified flag. Counts and unratified parts stay ordinary tests.

**Session's note:** the question said that today a builder may never weaken a test to fit the code, ratified or not. That is section 6 of the build plan, `docs/prds/evaluation-core.md`.

### 1.8 Every other test

The question listed eight proposals that decide something, beside "most are ratified; counts not ratified".

**Leo picked:** "No objection".

**What the question listed:**

1. Cards D6, D7, D8, C2 and part of B7 rest on what a cycle is, whose contract sentences are pending (task 11418). D7 (two cells that read each other) and one variant of D6 (a scope and one of its members read each other; a third place below the scope takes the scope's failure) answer "cycle"; the others form no ring and answer values. They are the plain cases: ratified.
2. Card A12: an inner solve given what an outer solve chooses follows each outer trial: 3, 7 and 7 in both orders. It rests on sentences the contract is to restate (task 11425). Ratified.
3. Card A6: a solve ends at the first candidate at which the guard holding its constraints goes absent. Ratified, with a note that this is the toy solve's rule; the contract leaves the real rule to the solve design.
4. Card A3: a solve that reads outside its what-if after opening one answers a refusal on your closed list: ratified. The failure's name is the engine's.
5. Card D2: that a request is told nothing while it waits: the engine's.
6. No count is ratified, so the facts only a count shows are not: that nothing wrong is stored for card A3's refusal (your ruling of 2026-12-07 promises it), that nothing is stored for a cycle or a depth failure, that a body never ran on an unready read (D2), that a result is not found across types (D3). Card C1's counts also run at smaller sizes than first written, because of time that grows as N squared and that no counter shows; the entry leaves that to a ticket.
7. Following from your ruling just now: no flag is ratified. 25 of the 27 flags are on the seven tests that are not ratified. All 27 go to task 11412 (the definition of "depended") as candidate examples.
8. Card A5, first part: its test opener supposes two places that read it but cannot take its answer (its answer is a list of what it read). By the letter of your ruling just now it does not keep the requirement: not ratified.

### 1.9 How later tests come

**Leo picked:** "One gate at the end (Recommended)".

**What the option said:** I file one pending decision gate with a dependency on each of tasks 10570 to 10576. When the last has landed it escalates to you, and a session brings every test not yet brought, today's included, as cards the same way. Until then they are ordinary tests.

**Session's note:** the gate is task 11526. "Today's" is the test `changing_a_limit_setting_reaches_every_path_whose_check_changes`, which landed on main on 2026-12-08 while the sitting was being prepared.

## 2. The marks, and what ratifying freezes

| Mark | What it records |
|---|---|
| **Ratified** | The answers the test writes are what the design answers: values, "absent", and failures as stated in the row. For a budget, what the host is told, and that no more places than the cap were resolved. Also a property the test asserts between runs, such as "the same answers whichever place is asked first". |
| **Not ratified: a count** | Every exact count the test asserts: body runs, lookups, places resolved, stored results. Where a count is the only evidence of some fact, the row's note says which fact. |
| **Not ratified: the engine's** | The test pins what the engine does where the meaning is open. |
| **Not ratified: a what-if that breaks the requirement** | The test's what-if supposes a place that does not take its opener's answer (ruling 1.4). |
| **Not ratified: a comparison only** | For this part the test writes no answer; it only checks that the core agrees with a fresh core. |
| **Not ratified: an instrument's verdict** | The assertion is what a checking tool reports (ruling 1.5). |
| **Not ratified: what was handed from last time** | What the core handed a run of its place's last answer, seen through a kind whose answer says so (ruling 9.2). |
| **Not ratified: a release** | How many kernel boxes are alive, beside the stored results or after a trim (ruling 9.3). |

In section 4, "Nothing else." in the "Not ratified" column means the test asserts nothing beyond what is ratified and the checks of the test bed (that the core comes to rest and each asked place is told one answer).

**What ratifying freezes** (ruling 1.7). A ratified answer does not change without Leo. Counts and unratified parts stay ordinary tests: a leaf of the build plan never weakens one to fit the code. The test `two_places_check_catches_resource_minted_id_in_result` is protected with the check it tests (ruling 1.5).

**Flags.** No flag is ratified (ruling 1.8, item 7). Six tests assert 27 flags between them: `view_reports_which_answers_depended_on_substitution` (2), `a_substitution_under_an_absent_parent_answers_absent` (6), `an_unassigned_unknown_inside_its_own_solve_never_reaches_the_solve` (2), `inner_solve_with_outer_dependent_inputs_follows_each_outer_trial_without_cycle` (6), `element_solve_independent_of_the_count_answers_under_every_count_trial` (10) and `absent_answers_are_indexed_with_their_ancestor_reads` (1). All go to task 11412, which is to write the English definition of "depended". Two meanings were set beside each other in the sitting: "read something supposed, directly or through other places", and "would have been different without the supposition". They give different flags on seven of the 27, and on an eighth if a failure that differs only in which operand it names counts as the same answer. The seven: in the test of the count on trial, the reads of elements 0 and 1 under each count and of element 3 under n := 3; in the test of the absent parent, the read of the guarded scope under x := 6; in the test of the unassigned unknown, the read under its second trial. The eighth is that test's read under its first trial.

## 3. Rulings made on a design before this sitting

Section 7 of `docs/evaluation-core-contract.sort.md`, a record made on 2026-12-07, lists them as a seat read them from the contract's Part C:

- Structure values with a solve inside (Part B, Example 11): two rulings of 2026-11-25. The example is marked as not checked.
- A view supposing `n := 5` of a cell that is 2 (2026-12-01). Since then: on 2026-12-08 Leo ruled "One rule for every view" (the contract's Part C, escalation esc-10893-14), which that entry says replaces, for this case, the ruling of 2026-12-01; and by ruling 1.4 above a design of this kind is never a ruled example. Its test is card A9 in section 4.
- An outer solve choosing `len` and an inner solve owning `k` under `k == 2` and `len + k == 50`: 48 and 2 (2026-12-02). Its test is card A13 in section 4.
- Whose instance an argument's expression makes: the writer's (2026-12-01). That record says its corpus entry did not run yet.

## 4. The tests

One row per test. "Card" is the number the test had in the sitting. The file is under `crates/reify-eval-core/tests/eval_core/`.


### A. What-ifs, and a what-if inside a what-if

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| A1 | `view_reports_which_answers_depended_on_substitution` | `views.rs` | Leaf ι: Views | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). Its two flags go to task 11412. |  |
| A2 | `a_substitution_under_an_absent_parent_answers_absent` | `views.rs` | Leaf ι: Views | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). Its six flags go to task 11412. |  |
| A3 | `read_outside_view_after_opening_it_fails_the_run` | `views.rs` | Leaf ι: Views | The solve answers a refusal: its body read outside its what-if after opening one. Its unknown answers "blocked by" the solve. | The failure's name, `ReadOutsideView`: the engine's. The counts. | The contract does not name this refusal. The second core's count is the only evidence that nothing wrong was stored for it. |
| A4 | `solve_reached_again_under_its_own_view_is_a_cycle_and_terminates` | `views.rs` | Leaf ι: Views | With the constraint edited to read the unknown, the solve answers the solution 1. | That the solve answers "cycle" while its constraint reads the solve itself: the engine's (ruling 1.2). The failure at the constraint asked from outside, "blocked by": the engine's. The count. | The entry requires "cycle" at the reading node; the test expects "blocked by" there. |
| A5 | `an_unassigned_unknown_inside_its_own_solve_never_reaches_the_solve` | `views.rs` | Leaf ι: Views | Nothing. | First part: its test opener supposes two places that read it but cannot take its answer (ruling 1.8, item 8). Second part, that the opener answers "cycle": the engine's (ruling 1.2). Its two flags go to task 11412. |  |
| A6 | `guard_that_reads_an_unknown_is_evaluated_per_trial_not_a_cycle` | `nested_views.rs` | Leaf λ: A view inside a view | x2 = 13, a/len = 20 and p absent, whichever is asked first. | Nothing else. | x2 = 13 rests on the toy solve's rule that an absent constraint holds; the contract leaves the real rule to the solve design. The test is its entry's design with the numbers of x doubled. |
| A7 | `mutually_dependent_solves_fail_as_one_cycle_whatever_the_demand_order` | `nested_views.rs` | Leaf λ: A view inside a view | The four answers (both solves, both unknowns) are the same whichever place is asked first, in both variants. Each of the four answers a failure. After the edit that cuts the loop, a/u = 5 and b/u = 5, equal to a fresh core. | Which failure each place carries ("cycle"; "blocked by its solve"): the engine's (ruling 1.1). The count. | The entry requires "cycle" at both unknowns; the test expects "blocked by its solve" there in one variant. 11 sets of values fit this loop. |
| A8 | `solves_coupled_through_arguments_are_a_plain_ring` | `nested_views.rs` | Leaf λ: A view inside a view | The six answers (on each side the solve, the unknown and the cell that hands over the other side's unknown) are the same in both orders. Each of the six answers a failure. | That the failure is "cycle": the engine's (ruling 1.1). The count. | 11 sets of values fit this loop. |
| A9 | `a_view_opener_that_took_in_nothing_of_the_outer_trial_answers_as_in_the_surrounding_state` | `nested_views.rs` | not an entry | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). | Not an entry of the counter-examples file. The test expects 2 under the what-if. Since `2a8c262a95` (2026-12-08) it also asserts that a snapshot edited so that n is 5 gives 5; that assertion was not on the card. The contract's Part C, "One rule for every view" (2026-12-08), has the ruling on this design. |
| A10 | `inner_solve_with_outer_dependent_inputs_follows_each_outer_trial_without_cycle` | `nested_views.rs` | Leaf λ: A view inside a view | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). Its six flags go to task 11412. | Its third variant is the case of the contract's Example 11 headed "An instance built from something on trial", on toy kinds, with a test opener in place of the outer solve. |
| A11 | `element_solve_independent_of_the_count_answers_under_every_count_trial` | `nested_views.rs` | Leaf λ: A view inside a view | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). Its ten flags go to task 11412. |  |
| A12 | `inner_solve_follows_outer_trial_when_its_view_reads_another_part_of_the_outer_substitution` | `nested_views.rs` | Added in review | w = 3, v = 7, slot/d = 7 and the outer solve answers (3, 7), in both orders of asking. | Nothing else. | Rests on the sentences of the contract's section 6 on what a solve met under another opener's what-if answers, which task 11425 is to restate. |
| A13 | `inner_solve_infeasible_under_all_but_one_outer_trial_is_found_by_the_outer_solve` | `nested_views.rs` | Added in review | len = 48 and k = 2, in both orders of asking. Already ruled on 2026-12-02. | Nothing else. |  |

### B. What a solve's trials rested on

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| B1 | `solve_rests_on_ordinary_values_its_constraints_read_under_trial` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | a1/u = 5 and a2/u = 8, in either order, in both variants, equal to a fresh core. t = 4 while w is 40, and 6 once w is 60. | Nothing else. |  |
| B2 | `rests_on_member_with_changed_content_invalidates_stored_solve` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | The solve answers 1. Once the input m.else is 15, the solve answers its own failure, "no candidate holds", equal to a fresh core. | Nothing else. | The failure is the toy solve's own; a Reify solve that decides nothing answers a value (Leo, 2026-12-09; ruling 9.4). |
| B3 | `solve_rests_on_inputs_its_trial_nodes_read_after_edit_and_across_places` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | A/u = 50 while A.y is 2, and 25 once it is 4. With both scopes, A/u = 50 and B/u = 25 in either order, equal to a fresh core. | Nothing else. | The test is its entry's design with other numbers: the entry has 5 mm and 2.5 mm. |
| B4 | `rests_on_check_evaluates_members_as_ordinary_answers_of_the_snapshot` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | The solve answers 7 before the edit. | After the edit: a comparison only (the solve and m equal a fresh core's). |  |
| B5 | `stored_solve_is_not_found_when_a_rested_on_member_comes_to_depend_on_a_substituted_path` | `rested_on.rs` | Added in review | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). It is the one solve among the seven: its unknown is a plain cell. | Its count is the only evidence that a stored failure was not found again. |
| B6 | `rests_on_check_stops_at_first_changed_member_in_first_read_order` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | The solve answers 2, and 1 after the edit. | The counts. |  |
| B7 | `rests_on_check_that_waits_on_a_running_reader_misses_instead_of_cycling` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | First part: x = 3 and c = 5; once the flag is true, x = 4 and c = 4, in both orders of asking. | Second part: a comparison only. The count. | The first part rests on what a cycle is (task 11418). |
| B8 | `final_state_finds_trial_results_when_solver_substitutes_final_content` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | The solve answers 3; r = 3 and c = 0, in both variants. | The counts. | The counts are all the entry asks for. The test is its entry's design with other numbers: the entry has 7 mm. |
| B9 | `change_and_change_back_refinds_a_view_opening_node` | `rested_on.rs` | Leaf κ: What a view-opener's trials rested on | u = 7, 5, 7 as m goes 3, 5, 3. p0/u = 9, p1/u = 6 and p2/u = 4 on both snapshots. | The counts. | The counts are all the entry asks for. |

### C. What a new snapshot inherits

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| C1 | `independent_solve_groups_fail_and_resolve_independently` | `inherited_view_openers.rs` | Leaf ν: Inheriting a node that opened a view | S/P/a = 1. S/P/c answers "blocked by" its solve. S/P/a and its solve equal a fresh core's on the design with group a alone. At N = 10, 100 and 300: g0 = 1, the last group answers 0, and every group equals a fresh core's. | The counts. | The counts run at N = 10, 100 and 300, not the sizes first written, because a fresh evaluation takes time that grows as N squared and that no counter shows. The entry leaves that to a ticket. |
| C2 | `edit_that_routes_a_rested_on_member_through_the_unknown_is_a_miss_not_a_cycle` | `inherited_view_openers.rs` | Leaf ν: Inheriting a node that opened a view | Before the edit: the solve answers 7, x = 7, c = 5, m = 5. After it, in both variants: the solve answers 4, x = 4, c = 2, m = 8; none is "cycle"; all equal a fresh core's. | That the debug mode reports no disagreement: an instrument's verdict. | Rests on what a cycle is (task 11418). |
| C3 | `edit_made_while_the_parent_is_still_evaluating_never_inherits_a_stale_answer` | `inherited_unfinished.rs` | Leaf ξ₁: Inheriting from a snapshot whose work was unfinished | area = 100 in C and 120 in P, in each of the three timings, each equal to a fresh core. | That the debug mode reports no disagreement: an instrument's verdict. |  |
| C4 | `entry_inherited_from_an_unfinished_walk_is_reconfirmed_before_it_is_served` | `inherited_unfinished.rs` | Leaf ξ₁: Inheriting from a snapshot whose work was unfinished | First model: x = 20 and y = 20 on S2, in both variants. Second model: r = 0, then n = 10. | That the debug mode reports no disagreement: an instrument's verdict. The count. |  |
| C5 | `path_dropped_from_demand_is_not_inherited_stale` | `demand_changes.rs` | Leaf ξ₂: A changed demand | First model: y = 12 on S1 and on S2. Second model: x = 10 on S2. Each equals a fresh core's. | That the debug mode reports no disagreement: an instrument's verdict. |  |
| C6 | `absent_answers_are_indexed_with_their_ancestor_reads` | `inheritance.rs` | Leaf μ₁: What a new snapshot inherits | First part: tt answers absent on S1 and 4 on S2, in both runs. | Second part: all of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). Its flag goes to task 11412. |  |
| C7 | `scope_gaining_a_member_compares_one_declaration_per_child_and_touches_nothing_below` | `inheritance.rs` | Leaf μ₁: What a new snapshot inherits | added = -1; every element answers 1; c0 = -1000; the last c answers N - 1. | The counts. | The counts are all the entry asks for. |
| C8 | `work_after_an_edit_stops_where_content_is_unchanged` | `inheritance.rs` | Leaf μ₁: What a new snapshot inherits | Each p answers its own index; c0 = -1000; the last c answers N - 1. | The counts. | The counts are all the entry asks for. The test is its entry's design simplified. |
| C9 | `repointing_a_passed_along_binding_reaches_the_child` | `inheritance.rs` | Added in review | R/D/C = 5, and 7 once D's binding names the other sibling. | Nothing else. |  |
| C10 | `child_a_rerun_body_stops_declaring_becomes_absent` | `inherited_children.rs` | Leaf μ₂: Inheriting a node whose body declared children | With the flag true: ok = true and the child answers 300. With it false: ok = true and the child's place answers absent, equal to a fresh core. | Nothing else. |  |
| C11 | `child_of_a_parent_answered_from_the_store_is_absent_when_not_declared` | `inherited_children.rs` | Leaf μ₂: Inheriting a node whose body declared children | With the flag true the child answers 300. With it false again: ok = true and the child's place answers absent, equal to a fresh core. | The count. |  |
| C12 | `branch_left_by_an_edit_is_not_evaluated_before_its_reader_is_rechecked` | `inherited_children.rs` | Leaf μ₂: Inheriting a node whose body declared children | r = 1050 while the load is 150. Once it is 50: r = 25, equal to a fresh core, and the place r/fea answers absent. | The counts. |  |
| C13 | `child_appearing_at_a_path_already_answered_absent_is_found` | `inherited_children.rs` | Added in review | With the flag false: ok = true and the child's place answers absent. With it true: ok = true and the child answers 300, equal to a fresh core. | Nothing else. |  |

### D. The store, cycles, limits and children

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| D1 | `a_body_learns_its_declaration_only_through_recorded_reads` | `bindings.rs` | Leaf β: Structure by declaration | R/P1 = [1, 2], R/P2 = [1, 2, 3], R/A = 10, R/B = 20, in both orders. | The counts. |  |
| D2 | `a_body_never_observes_an_unready_read` | `sections.rs` | Leaf δ: The store | R/c = 9. | That the request is told nothing while a section it waits on is held: the engine's. The count. | The count is the only evidence that the body never ran on an unready read. |
| D3 | `values_of_different_types_never_share_a_content` | `store.rs` | Leaf δ: The store | B/r answers a wrong-type failure; I/r = 11. | The count. | The count is the only evidence that a result was not found across types. |
| D4 | `two_places_check_catches_resource_minted_id_in_result` | `two_places.rs` | Leaf δ: The store | Nothing. | All of it: an instrument's verdict (ruling 1.5). | The test of the two-places check. Weakening it counts as weakening that check. |
| D5 | `order_check_detects_result_mutated_through_exclusive_resource` | `sequences/order.rs` | Leaf δ: The store | Nothing. | All of it: an instrument's verdict (ruling 1.5). | A test of the order check, on a kind that breaks a requirement on purpose. |
| D6 | `a_binding_to_a_sibling_place_is_not_a_read_by_the_declaring_scope` | `cycles.rs` | Leaf ε: Cycles | First variant: R/s/a = 3. Second variant: R/s/a, R/s and R/s/plan answer "cycle". | Nothing else. | Rests on what a cycle is (task 11418). |
| D7 | `two_cell_ring_answers_cycle_on_both_whatever_is_demanded_first` | `cycles.rs` | Leaf ε: Cycles | R/a and R/b answer "cycle", in all three orders of asking. | The counts. | Rests on what a cycle is (task 11418). |
| D8 | `conditional_mutual_reference_without_a_ring_of_running_bodies_is_not_a_cycle` | `cycles.rs` | Leaf ε: Cycles | With f true: a = 2 and b = 2, asked together, and on a second core asked one after the other, b first. With f false: a = 1 and b = 1. With f true again: 2 and 2. | Nothing else. | After each edit the two places are asked together only. Rests on what a cycle is (task 11418). |
| D9 | `depth_limit_failure_is_a_fact_about_the_path_not_shared_by_content` | `limits.rs` | Leaf η: Limits and the paths budget | Under a depth setting of 64: the node at depth 65 and its leaf answer the depth failure, the 63 leaves above answer "blocked by" what they read, and root/shallow/leaf = 1, in both orders of asking. Under 72: root/deep/leaf = 1 and the node at depth 65 answers a value. Set back to 64 it is the same snapshot, with the same failures. | The count. |  |
| D10 | `shared_exponential_tree_ends_by_paths_budget_not_node_budget` | `budgets.rs` | Leaf η: Limits and the paths budget | Each of the three capped requests ends with exactly one error carrying its cap. The first two resolved no more places than their caps. The small tree answers 256. | That no answer is told for the place asked: the engine's. The exact counts of places resolved and of body runs. |  |
| D11 | `children_declared_in_a_loop_get_distinct_paths` | `children.rs` | Leaf θ: Children declared by a running body | The call and its three children answer 120, 10, 20, 30; then 130, 10, 25, 30; then 130, 30, 25, 10. | The counts. |  |
| D12 | `one_inner_call_site_reached_from_two_outer_calls_gets_two_paths` | `children.rs` | Leaf θ: Children declared by a running body | 3 and 103; then 3 and 203; then 1, 4, 2, 4; then 1, absent, 4, absent. | The counts. | The test is its entry's design simplified: one call with two sites. |
| D13 | `body_declared_child_is_shared_and_resolvable_without_rerunning_its_parent` | `children.rs` | Leaf θ: Children declared by a running body | R/c1/result = 8 and R/c2/result = 8; the second call's child answers 4 on both snapshots. | The counts. |  |
| D14 | `unbounded_body_declared_recursion_stops_at_the_depth_limit_with_one_failure` | `children.rs` | Leaf θ: Children declared by a running body | R/v and the four places below it answer "blocked by its child"; the sixth answers the depth failure (setting 5). On the second core R/a and R/b answer the kind's own failure, "out of work". | The counts. | Two of the counts are the only evidence that nothing is stored for a depth failure and that a kind's own stored failure is found again. The test is its entry's design simplified. |

### E. Limits, joining, budgets and reads

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| E1 | `changing_a_limit_setting_reaches_every_path_whose_check_changes` | `limit_changes.rs` | Leaf ξ₃: A changed limit setting | Under a depth setting of 64: root/leaf, root/next^2/leaf and root/next^3/leaf answer "blocked by" what they read, and root/next^64/leaf the depth failure. Under 100: all four answer 1. Under 3: root/leaf and root/next^2/leaf answer "blocked by", root/next^3/leaf and root/next^64/leaf the depth failure. Each set equals a fresh core's. Under a children setting of 1,000 the call answers the children failure. | The counts (fewer places resolved than a fresh core). | "Blocked by" names the binding read, not the depth failure. The entry says the call fails at the first child over the limit; the test asserts only the failure and its limit. |
| E2 | `first_evaluation_of_a_fold_over_n_elements_runs_its_body_once` | `joining.rs` | Leaf ζ: Joining a run in flight | At n = 100, 1,000 and 10,000 the total is 3n. | The counts. | The counts are all the entry asks for. The value is asserted in a helper. The elements are identical. |
| E3 | `inner_solve_independent_of_the_outer_trial_runs_once` | `nested_views.rs` | Leaf ζ: Joining a run in flight | z = 25, y = 35 and len = 25, asked together. | Asked one at a time in three orders: a comparison only. The counts. | len = 25 is the first candidate that fits: the toy solve's rule. The count is the only evidence that an inner solve runs once whatever the outer one tries. |
| E4 | `cold_reads_between_nodes_of_one_kind_do_not_deadlock_and_identical_runs_are_shared` | `scheduling.rs` | Leaf τ: Scheduling and budgets | area = 400 alone; 400 at both scopes together; 400 on the edited snapshot though the request that started the work was ended. | The counts. | The counts are the only evidence that equal places share one run and that the run was not started again. |
| E5 | `budget_exhaustion_is_one_request_error_and_stores_nothing` | `budgets.rs` | Leaf τ: Scheduling and budgets | Request A ends with exactly one error carrying its cap of 10,000. Request B, live with it, is not ended and answers 16. The two later requests are not ended, and each answers 2^d, the sum of the tree of depth d. | That A is told no final or pending answer: the engine's. The counts. | Which depth is asked last depends on how far the engine got. That nothing is stored for the exhaustion is not shown directly. |
| E6 | `solver_budget_exhaustion_is_stored_and_request_budget_exhaustion_is_not` | `budgets.rs` | Leaf τ: Scheduling and budgets | The solve answers 3 under a limit of 3. Under a limit of 2 it answers its own failure, "out of iterations", at both places. On other inputs, a request with a time budget ends with exactly one error carrying the budget, and a request without one answers 2. | That the ended request is told no final or pending answer: the engine's. The counts, stored results included. | The failure is the toy solve's own; a Reify solve that decides nothing answers a value (Leo, 2026-12-09). 2 is the first candidate that fits: the toy solve's rule. The second place finds the first one's stored failure, so cold and warm are not compared here. The counts are the only evidence that the solve's failure is stored and that nothing of the solve is stored at the request's end. |
| E7 | `read_all_of_child_declarations_starts_every_child_before_waiting` | `answer_reads.rs` | Leaf υ: What an answer read, and what read it | T = 12. What the core lists as read by T is its three children, in the order it asked for them. | That no failed claim is reported and that four re-runs were made: an instrument's verdict. That after one turn three sections are running and no final or pending answer has been told. The counts. | The test does not show when the parent began to wait. |

### F. What was there last time

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| F1 | `equal_roots_share_results_but_not_place` | `previous.rs` | Leaf π: What was there last time | The target at each place: 10 and 10; then left 12, right 10; then right 11. | What was handed from last time and the reports of what changed, in answers found again too (ruling 9.2). The counts. | Seen through a kind whose answer says what it was handed. The test does not assert the entry's "index entries untouched". |
| F2 | `identical_lookups_in_flight_run_the_body_once` | `previous.rs` | Leaf π: What was there last time | Both solves answer the same result on each snapshot, 3 on the first, equal to a fresh core handed the results not claimed deterministic. | That the answer on the second snapshot is 3: 1, 2 and 3 all fit, and a cold solve gives 1. The counts. | Agreement at two places rests on the contract's 5.6, at most one live result per key. The count does not tell a run joined in flight from a result found in the store. |
| F3 | `previous_is_last_final_answer_outside_views_and_changed_covers_only_reads_made` | `previous.rs` | Leaf π: What was there last time | Nothing. | All of it: its what-if supposes a place that does not take its opener's answer (ruling 1.4). | `previous_questions::q_c13b_a_node_under_a_view_is_handed_nothing_and_keeps_its_claim_but_its_solve_does_not` is cited in the contract's Part C for one rule this test shows, that a run under a what-if is handed nothing. |
| F4 | `previous_found_at_body_declared_child_after_argument_change` | `previous.rs` | Leaf π: What was there last time | The target: 100, then 101, then 100. | What was handed from last time and the reports of what changed, in answers found again too (ruling 9.2). The counts. | Seen through a kind whose answer says what it was handed. |
| F5 | `kept_state_reaches_next_run_at_same_path_after_input_change` | `previous.rs` | Leaf π: What was there last time | The target: 1000, then 1010, then 1020. | What was handed from last time, the kept state included, and the reports of what changed (ruling 9.2). The counts. | Seen through a kind whose answer says what it was handed. |
| F6 | `returning_the_previous_result_keeps_its_content_and_spares_its_readers` | `previous.rs` | Leaf π: What was there last time | r = 8 on the first snapshot, in both variants. | That r is 8 again after the edit, where a cold evaluation gives 27. The counts. | Changed by task 13232 (2026-12-30). The toy shape used to return its old box without asking for its kernel section, which broke the requirement O2. It now asks for the section whether or not it was handed a box, and the section gives the old box back. With the first request live, its body starts twice and ends once, where the entry says it runs once: the contract's 4.4 drops a body at a costly step until a demanded path waits on it. |
| F7 | `warm_started_hashable_result_with_unchanged_value_keeps_content` | `previous.rs` | Leaf π: What was there last time | u = 5 and its reader 6 on both snapshots. | The counts. | 5 is the first candidate that fits, cold or warm: the toy solve's rule. The solve returns the very result it was handed, so the test does not show that a newly made equal value keeps its content. |
| F8 | `warm_start_never_changes_whether_a_solve_succeeds` | `previous.rs` | Leaf π: What was there last time | Over [0, 100] all four cores answer the toy minimiser's own failure, "not uniquely determined". | The answers over the narrowed ranges (the test accepts 20 or 80 for either). The counts. | Protected with the check it exercises, solving cold and warm: weakening it counts as weakening that check. It would pass on a core that never handed a last result. The failure is the toy kind's own. |
| F9 | `warm_started_trials_file_an_alternative_rested_on_set_beside_the_cold_one` | `previous.rs` | Leaf π: What was there last time | The solve answers 2 on all three snapshots, and the second solve 2, equal to a fresh core handed the results not claimed deterministic. | The counts. | The counts are the only evidence that the two records are kept side by side. The entry's guards are not in the test, and it has no place where two records apply. |

### G. Determinism, freshness and progress

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| G1 | `seeded_reader_of_nondet_result_not_found_after_remake` | `seeding.rs` | Leaf ο: Determinism and the nonce | f = 8 on both cores, in both variants. | The counts. | The counts are all that tells the variants apart: the second core measures again where the shape is not claimed deterministic, and finds the stored measure where it is. |
| G2 | `debug_mode_catches_a_false_determinism_claim` | `debug_mode.rs` | Leaf ο: Determinism and the nonce | Nothing. | All of it: an instrument's verdict (ruling 1.5). Its two answers are those of a kind that breaks a requirement on purpose. | Protected with the check it exercises, the debug mode's re-run of claims: weakening it counts as weakening that check. |
| G3 | `answers_downstream_of_a_nondeterministic_result_equal_a_fresh_evaluation_seeded_with_it` | `determinism.rs` | Leaf ο: Determinism and the nonce | Given n = 70.00000000000006, v is false and there are 7 elements; given n = 69.99999999999951, v is true and there are 6. Each equals a fresh core handed the n results. Both values of n are within 1e-9 of 70. | Which input gives which n: the toy kind's. The counts. | The counts are the only evidence that the fresh core used the n it was handed. |
| G4 | `exclusive_section_handle_offers_cancelled_progress_emit_without_waiting` | `freshness.rs` | Leaf σ: Freshness and progress | 40, final, when the section finishes. While it runs the request is shown a partial value marked intermediate, gets every progress note, and is told no final answer. Where the only request was ended, the section sees that it is cancelled. | That all three partials are shown, and by the second turn; the order of partials and of notes; no pending answer meanwhile; no partial after the section ends: the engine's. The counts, stored results included. | The entry asks for a check of a signature; the test uses the calls at run time. |
| G5 | `reader_of_an_emitted_partial_is_recomputed_when_the_input_becomes_final` | `freshness.rs` | Leaf σ: Freshness and progress | While p shows 350, the request for verdict is shown true and the one for peak 350, each marked intermediate. Then verdict is false and peak 420, final; verdict is false on the edited snapshot; the identical instance answers 420, 420 and false. | That the batch of events looked at for each request shows exactly one intermediate answer: the engine's. The counts, stored results included. | The test does not ask peak on the edited snapshot, which the entry requires. |
| G6 | `intermediate_answer_becomes_final_in_its_snapshot_and_descendants` | `freshness.rs` | Leaf σ: Freshness and progress | r is shown 350, intermediate, on both snapshots, then told a final answer on both. When an input is then edited and the work fails outside the inputs, r is told pending, with the error and its last final answer, 420. The progress note x sends says it was handed 420 from last time. | That the first two final answers equal a fresh core's: a comparison only. That the batch of events looked at for each of the first two requests shows exactly one intermediate answer: the engine's. The counts. |  |
| G7 | `a_transient_failure_does_not_survive_into_a_later_snapshot` | `freshness.rs` | Leaf σ: Freshness and progress | When f fails outside the inputs, c is told pending, with the error and no last answer. On the edited snapshot c and c_again answer false. No request is told a final "blocked by". | The counts, stored results included. | The counts show no stored result of f's kind or c's once the first request is told pending. |
| G8 | `progress_reaches_watcher_and_never_changes_result_or_key` | `freshness.rs` | Leaf σ: Freshness and progress | f and its reader answer the same whether or not the host takes events during the run, and the reader answers 420 on a new core given either store. The request gets each of the five progress notes. | The order of the notes, and that each comes once: the engine's. The counts. | The test shows that taking events changes nothing. It has no run of a kind that sends no notes. |

### H. Ownership and trimming

| Card | Test | File | Entry under | Ratified | Not ratified | Note |
|---|---|---|---|---|---|---|
| H1 | `looking_inside_a_passed_opaque_value_is_a_recorded_read` | `store_budget.rs` | Leaf ρ: Ownership, trimming and release | In the variant whose shape is claimed deterministic: the edge named is 0, on the first request and on the last. In both variants the empty request with a small store budget is not ended for it. | The variant whose shape is not claimed deterministic: the edge named is 1, then 2, the places the test sets its kernel to turn the edges by. The counts. | Changed by task 13232 (2026-12-30). The kernel used to turn the edges by its own count of builds, which broke the requirement O16. |
| H2 | `a_nondeterministic_answer_is_pinned_for_every_reader_in_its_snapshot` | `store_budget.rs` | Leaf ρ: Ownership, trimming and release | On the first snapshot x = 10, m = 1000, v = 1010. On the second, m and v come from one x: given x = 20, m = 8000 and v = 8020; the same with the debug mode on. The request with a store budget is not ended for it. | That x is 20: the kind's tolerance allows 19 to 23, and a cold run gives 21. That the debug mode reports no disagreement: an instrument's verdict. The counts, the rise in results trimmed included. | The test also asks for x itself, so what keeps x may be the answer told and not only the snapshot. It does not show when the trim happened. |
| H3 | `remade_nondeterministic_result_gets_new_content_and_downstream_reruns` | `trimming.rs` | Leaf ρ: Ownership, trimming and release | The answer is the same on the three requests, one of them after the trim. | That a fresh core handed the results not claimed deterministic agrees: a comparison only. That no box is alive after the trim: a release. The counts. | The runs do not show that the remade result has a new content: the trim removes all three results anyway. |
| H4 | `results_reached_only_from_trials_are_trimmed_first_and_released` | `store_budget.rs` | Leaf ρ: Ownership, trimming and release | t = 7 and m = 343, and 343 again. After the drain the store is within its budget of 8, and the request is not ended for it. | That as many boxes are alive as shape results are stored: a release. The counts. | 7 is the first side that fits: the toy solve's rule. The test does not assert the "trimmed first" of its name; `store_budget.rs` has a neighbour that does. It asks again for the volume only, not the shape. Task 11995 is to add to the rule: the results of the trial a solve accepted are kept. |
| H5 | `trimmed_shapes_released_once_and_slider_session_stays_bounded` | `store_budget.rs` | Leaf ρ: Ownership, trimming and release | At each of 300 steps the request for both fillets is told two final shapes of equal volume; after the drain the store is within its budget of 8, and no request is ended for it. Made again after the trim, the first fillet has the volume the last pair had. | That as many boxes are alive as shape results are stored, and none after the trim: a release. The counts. | The test makes 299 edits. It does not check which place supplied which shape of a pair. No volume is written, no content is compared, and releases are not counted one by one. |
| H6 | `every_shape_produced_for_a_dropped_body_is_released` | `trimming.rs` | Leaf ρ: Ownership, trimming and release | Nothing. | All of it: the boxes made are the set-up; the boxes alive are a release. | The entry's variant, a body that holds its box while it waits, is the next test in the file. |
| H7 | `trimming_a_nonce_result_leaves_its_dependents_reclaimable` | `trimming.rs` | Leaf ρ: Ownership, trimming and release | g = 512, and 512 again after the trim. | That two boxes are alive before the trim and none after: a release. The counts, stored results included. | The test does not show the entry's reason: the trim removes all three results anyway. |

## 5. Tests not yet brought

None. All 79 entries of the counter-examples file have a test on main, and each has a row in section 4. The gate that brought the last 31 is task 11526.

## 6. What these rulings bear on elsewhere

On Leo's word ("Append all (Recommended)") the session appended a dated note to the details of four tasks:

- Task 10610, the solve design: ruling 1.1 (on the two designs a loop on which 11 sets fit fails, with no failure word ruled), ruling 1.2, ruling 1.4 (a what-if may suppose only places that take its opener's answer, for every kind), and the note on card A6.
- Tasks 11418 and 11425, the contract's edits on what a cycle is and the restatement of its section 6: ruling 1.1, ruling 1.2 (that a solve which reads itself answers "cycle" is the engine's) and ruling 1.4 (meaning is defined only for a what-if that keeps the requirement).
- Task 11412, the definition of "depended": the 27 flags of section 2 as candidate examples, and that its examples need an opener that keeps the requirement.

## 7. How this was made, and what nobody reviewed

- **The cards.** Twelve seats each read a group of tests, with every helper the tests call, on main at `a8321735ed`, and wrote each as a card: the nodes at their places, the events in order, and each thing the test asserts. Seven seats checked every card against the test source. Their counts, each seat counting the separate claims it checked: 1,600 claims; 1 fault that would have misled a ruling, corrected; 11 wrong details; 54 faults of wording.
- **The blind reading.** Seven seats were given each card with the expected answers and the test's name removed, and the contract, and worked every answer out from the contract's text. Of 288 assertions about the designs, as the session compared them, the reader got the test's answer in 271 and another answer in 2: the failure at the unknowns in one variant of the test of two solves that need each other, and at the reading node of the solve that reads itself. Two further seats compared the same rows and found the same two.
- **The reviews.** Three rounds of a critic and two of a fact check read what was put to Leo. The question of ruling 1.2, the second form of the question of ruling 1.4, and the questions of rulings 1.8 and 1.9 were written after the last review, and no seat read them.
- **A stale premise.** The question of ruling 1.4 was first put on the contract as it stood at `a8321735ed`. Leo's ruling "One rule for every view" landed on main later that day. The session told him so before it put the question again.
- **Nothing was run.** What a test expects is taken to be what the engine does because the tests are on main, which the merge gate passed.
- **The rows of section 4** were written by the session from the cards after the rulings. One seat then checked every row against the cards and the test source: of 372 statements it found one wrong detail in a row (card D8, corrected) and two faults of wording (corrected).
- **The working files**, with every card, every seat's return and the questions as put, are outside the repository: `/home/leo/.claude/spawn-briefs/reify-spec-form-2026-12-07/ratify-tests/`.

## 8. Leo's rulings of 2026-12-16: what "depended" means

Escalation esc-11412-1, task 11412; the contract's Part C, "What "depended" means", gives the four picks with their options, and the new bullet of the contract's section 6 states the rule. A flag below is "depended" (D) or "did not depend" (N), for a read the opener makes through its what-if.

### 8.1 The sorting session's example, ratified

A solve owns `u`, trying 0 to 9. Its constraints are c1: `u >= 3` and c2: `(if g then u else w) <= 5`, where `g` is false and `w` is 7.

**Leo picked:** "Ratify (Recommended)".

**What the option said:** c1 false, depended. c2 false, did not depend (it read g, then w, never u). The solve finds no u. It goes into the ruled examples.

| Read, under the trial `u := 0` | Answer | Flag |
|---|---|---|
| c1 | false | D |
| c2 | false | N |

**Session's note:** c2 is false under every trial and is the answer of the state the what-if was opened in, so the solve decides no value for `u`. No test pins this example yet; the rule it follows is pinned by the trial-truth check (K3, K4), which task 12208 regrades as a check against this ruling.

### 8.2 The other designs shown at the sitting

The sheets put to Leo showed further small designs: `z = u * 0` (a reader of `z` depended), an element of a collection whose count a solve chooses (depended, whatever its value), a member under a guard on `u` (depended), and a member made by a constructor call before or after the expression read `u` (by the order its evaluator asked). They illustrated the options; only 8.1 was put to him as a ruled example. They are in the sitting's working files, `/home/leo/.claude/spawn-briefs/sitting-2026-12-16/depended-11412/` (DRAFT2.md and sheets/), outside the repository.

### 8.3 The 27 flags of section 2

They stay unratified: their tests suppose plain cells, which ruling 1.4 keeps out of the ruled examples. The new section 6 bullet decides what each would be under a what-if that keeps the requirement.

## 9. Leo's rulings of 2026-12-30: the tests built since the first sitting

Escalation esc-11526-1, task 11526: the 31 tests of cards E1 to H7. Each ruling is Leo's choice among options put to them in a dialog, quoted by its label. "What the option said" is the session's wording, not Leo's.

### 9.1 What a request is told before its final answer

Cards G4 to G8. **Leo picked:** "Ratify what is promised (Recommended)".

**What the option said:** Partial values are shown, marked intermediate. Every progress note arrives. A place whose work ran out of memory is told pending, with the error and its last final answer if it had one (G6: 420; G7: none). G4: no final answer while the work runs, and work whose only request was ended sees that it is cancelled. Left to the engine, as the contract does not say: whether every partial must be shown (G4 sends 10, 20, 30 and the test sees all three), their order, and by which turn.

**Not picked:** "Final answers only"; and, named in the question, the exact sequences the tests see, which would forbid an engine that shows only the newest of several partials.

### 9.2 What a node is handed from last time

Cards F1, F4 and F5, which see it through a toy kind whose answer says what it was handed. **Leo picked:** "Only the targets (Recommended)".

**What the option said:** Ratified: 1000, 1010, 1020, and the same part in F1 and F4. The rest stays an ordinary test. The promise still gets one ruled example: in G6 a node that breaks no such rule sends a progress note saying it was handed 420, its last final answer.

**Session's note:** the rule meant is the contract's 5.6, "A result does not show how it was reached". The three tests also expect a report of "what changed" for a read of a snapshot input. The contract's 5.7 gives that report for a read "that named a place" and does not say whether an input counts. That is not ruled.

### 9.3 What the store and the kernel hold

Cards H1 to H7. **Leo picked:** "The store's budget only (Recommended)".

**What the option said:** Ratified: the store is at most 8 once the work has come to rest (H4 once, H5 at each of 300 steps), and in H1, H2, H4 and H5 no request is ended for its store budget. The release of boxes stays an ordinary test, so H6 has nothing ratified.

### 9.4 Everything else

**Leo picked:** "No objection (Recommended)". The items put to them that decide something, beside "final answers are ratified as the tests write them; no count is":

1. Where several candidates fit, a toy solve takes the first it tries. Ratified where a cold start gives the same (E3: 25; E6: 2; F7: 5; H4: 7). It says nothing of how a Reify solve chooses.
2. Where several answers are acceptable, the relation is ratified, not the number (H2, G3), after the ruling of 2026-12-07 "A relation".
3. F2: two identical solves asked together agree, even where several candidates fit. The ruling of 2026-12-07 had left agreement at two places open; the contract now has "At most one result per key is live". That both answer 3 on the second snapshot is not ratified.
4. Two toy kinds appear to break requirements on kinds: F6's shape asks for no kernel section when given its old box (O2), and in H1's first variant a kernel's build counter changes a later answer (O16). What rests on them is not ratified. A task is filed to settle it: task 13232.
5. F3 is not ratified: its what-if supposes a plain cell (ruling 1.4).
6. G2 and F8 are protected with the checks they exercise, re-running nodes that claim to be deterministic and solving cold and warm, as `two_places_check_catches_resource_minted_id_in_result` is (ruling 1.5). Weakening one counts as weakening its check.
7. Failures of toy solves (E6, F8, and B2 of the first sitting) are the toy kinds' own. A Reify solve that decides nothing answers a value (Leo, 2026-12-09).
8. A request that runs out of its budget gets no final or pending answer (E5, E6): the engine's, as ruled for card D10 (ruling 1.3).
9. E7: what a node read is its three children, in the order it asked: ratified, after the ruling of 2026-12-07 "Exact, no-view nodes".
10. Where the only expected value comes from a fresh core (parts of E3, G6 and H3), the mark is "a comparison only".

**Since then (task 13232, 2026-12-30).** Item 4 is settled from the contract's text: both toys were at fault, and both were changed to keep the requirement. No word of the contract changed. What rests on them stays not ratified until Leo rules on it.

### 9.5 What was held back

Nothing. The session searched the open tasks by the files these tests are in, and read the branches of tasks 11995 and 12293: neither changes an expected answer of the 31 tests.

### 9.6 How this was made, and what nobody reviewed

- **The cards.** Four seats wrote them from the test source at `c91bb33e4b8`; four others checked every card against it. The checks found four statements that would have misled a ruling, all about card H4, one missing assertion (E2's total), and lesser faults, all corrected.
- **The blind reading.** Four seats, given the cards without the expected answers, and the contract, worked the answers out. None of their replies contradicts a test. Some give two readings or say that the text leaves the point open; those points were put to Leo or are not ratified. E2's total was added after the reading and was not put to a reader.
- **The reviews.** A critic of another model family read the questions and rows twice. The first pass found six blockers. The second found them met and named eight corrections, which were made. No seat read those last corrections or the shortened questions of the dialog.
- **The first 49 tests.** The text of 10 has changed since `a8321735ed`: cards A9, B9, C4, C10, C11, C12, C13, D4, D5 and D10. In none did a ratified answer change. The session compared the tests' text and the test helpers they call, by name.
- **Nothing was run.** What a test expects is taken to be what the engine does because the tests are on main, which the merge gate passed.
- **The working files** are outside the repository: `/home/leo/.claude/spawn-briefs/ratify-2-11526/`.
