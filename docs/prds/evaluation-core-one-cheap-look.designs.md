# Evaluation core, "a costly step waits for a demanded path": the designs of the bench

**Status:** Part of the PRD `docs/prds/evaluation-core-one-cheap-look.md`, which Leo approved on 2026-12-15; this is its third part. The leaves named below are the tasks α #12117, β #11524, γ #11515, δ #12118 and ε #10926. It is the table leaf α builds from: every design that has shown a rule growing where it should not, with how it is made, what is counted on it, and the bound it must meet once the leaf that owns it has landed.

**Where the figures come from.** Every figure was measured on scratch builds that were never merged (reports CL and PS of the PRD's section 2), with toy kinds, on a tree whose merge base with main is `8891483d19`. "Plain" is main's walk with its decision replaced by "always re-check". The scratch built the rule with the repair of leaf ε switched on; the column "after γ" gives the figure with that repair off (CL 3.4), because γ lands without it. In the scratch a child a running body declared was decided by the first attempt's search, not by the test the plan starts from (PRD decision D4), so the figures of designs with declared children may move by a constant per child. The figures are the expected shape. Leaf α measures main as it is and pins what it finds; a different constant is not a finding, a different growth is.

**The reference construction** of each scratched design is its builder function in the scratch tests, named in brackets: `scratch_g1.rs` (G), `scratch_cheap_shapes.rs` (C) and the helper `deep_branch.rs`, under `crates/reify-eval-core/tests/eval_core/` at commit `85a7ff700c` of the unmerged branch `task/t3-readerfirst-11515-measure`. Leaf α writes the designs fresh; the table gives what each must contain.

**The form of a test.** Each design is run at three sizes that span at least a factor of ten. The sizes below are the scratch's; leaf α may lower them so that no test is the slowest of its tier. Every test first asserts that each answer told equals a fresh core's. Then it asserts its bound in the house form (`toy::assert_same_at_every_size` on the count less its slope times the size), or, where the tree it lands on does not meet the bound, asserts the growth that tree shows and names the task that owns it (PRD decision D11). "Touched" is `Counters::index_entries_touched` for the edited snapshot. Every design has two snapshots: the first evaluates a demand and leaves the request live; the second is the first edited, and the counts are the second's.

**Toy kinds the designs need** (leaf α; none of these is on main): a costly kind that reads its source and then computes in a section on a resource of its own that counts its runs, with an answer that changes when its source does; the same with an answer that does not change; a call that declares a costly child and reads it; a call whose child's declaration depends on a value it read; a node that reads a count, then declares and reads that many elements; a node that reads N nodes found in the store and then a costly child; a node that reads two refs in one `read_all`; a node that declares T costly children and reads them; a node that reads N refs in one `read_all`; a node that fails outside the inputs after one read. Main has the picker and the cell. A design marked **S** needs a sectioned costly kind.

## A. Nothing costly: cells and scopes only

On these the rule must cost what the plain walk costs. In every row `h = g / 100` and the edit takes `g` from 30 to 31, so that `h` stays 0, unless the row says otherwise.

| Design (scratch label; builder) | How it is made | Sizes | Plain | After γ | After ε | Flipped by |
|---|---|---|---|---|---|---|
| A fan-out read in reverse order (S1; G `s1`) | N parts `p_i = h + a_i`; a total over the parts, read last to first; the first snapshot demands every part and the total, the second the total | N = 100 / 1,000 / 10,000 | 3 | 3 | 3 | none; a control that the first attempt failed (2N + 3) |
| The same, read first to last (S1f; G `s1`) | as above | N | 3 | 3 | 3 | none |
| Narrowed demand (S3; G `s3`) | `p` over `h`; N readers `w_i` over `[p, a_i]`; the first snapshot demands every `w_i`, the second the first or the last of them | N | N + 2 | N + 2 | N + 2 | **task #12070**, to a flat count: the second snapshot's first request collects what its demand keeps, the smaller part, and touches 8 index entries in 43 bookkeeping steps at every N (41 before task #11515 counted keeping work as bookkeeping steps) (`s3_narrowed_demand_keeps_the_last_reader`, `..._the_first_reader`, which also hold the bookkeeping steps flat); main was pinned at N + 3, the entries let go one at a time |
| Parts over a clean value and a changed one (S4; G `s4`; three forms) | `q = g / 200`, flat or over a cell of its own; `m_i = h + a_i`; N parts over `[q, m_i]`, all demanded; in the third form the first snapshot asks `h` first | N | 5 | 5 | 5 | none |
| Chains whose content changes (S5; G `s5`; four forms) | a chain of d cells over `g`, each cell with or without an input of its own; the top or every cell demanded | d = 10 / 100 / 1,000 | 2d + 1 | 2d + 1 | 2d + 1 | **γ**, by a constant factor on the two forms with only the top demanded: main was measured at 3d there |
| A top over a second value and the total (S6; G `s6`; two forms) | the fan-out, plus `top` over `[x, total]` with `x` an input or a node over one; the first snapshot asks every part, the total and `top`, the second `top` | N | 3 | 3 | 3 | none |
| Parts that read an untouched higher value first (S7; G `s7`; two orders) | `q` a clean chain of three over an input `u`; N parts over `[q, h, a_i]` or over `[h, q, a_i]`, all demanded | N | 3 | 3 | 3 | **γ**: main was measured at 2N + 6 on the first order (the defect Leo ruled on 2026-12-15) and at 4 on the second |
| All parts demanded, a tall clean value first (S8; G `s8_…`) | `m_i = h + a_i`, not demanded; N parts over `[q, m_i]`, `q` read first, all demanded | N | 3 | 3 | 3 | none |
| Task #10926's model (S9; G `s9_task_10926_model`) | N parts `p_i` over `a_i`; a total over them; `x` over `xin`; `r` over `[total, x]`; the parts and `r` demanded; the edit changes `xin` | N | N + 6 | N + 6 | 6 | **ε** |
| A wide untouched aggregate read first (WIDTH, WIDTH-xk; G `width`) | `z = g / 200`; `y` over `h`; `x_i` over `[z, a_i]`; N chains of four cells; `s` over their tops; N nodes `P_i` over `[s, y, x_i]`; the first snapshot asks `h`, `z`, then every `P_i`, the second every `P_i` | N | 5 | 5 | 5 | none; the "certain" ordering cost 4N + 11 |
| The same with contents changing (WIDTH-chg) | as above, `h` and `z` changing | N | 8N + 8 | 8N + 8 | 4N + 8 | **ε** |
| Two chains under one top (DEPTH; G `depth`; three forms) | `z = g / 200`; a chain of M cells over `h` and one over `z`, crossed or not; `D` over both ends, the only demand | M = 10 / 100 / 1,000 | 5 | 5 | 5 | none; the "certain" ordering cost 3M + 7 |
| The same with content changing (DEPTH-chg) | as above, `h` changing | M | 3M + 7 | 3M + 7 | 2M + 8 | **ε** |
| A second changed value, read high or low (G `s7q`, `s1_with`; four forms) | S7 or S1 with a second edited input read last | N | 5 | 5 | 5 | none |
| K changed values under chains (MANY; G `many`; d = 3 and 30) | K inputs, each under its own chain of depth d whose bottom divides it by 100; one top over all chain tops; every input edited by one | K = 100 / 1,000 / 10,000 | 2K + 1 | 2K + 1 | 2K + 1 | none; the "certain" ordering cost about K times d |
| The same with contents changing (MANY-chg) | as above | K (to 2,000 at d = 30) | 6K + 3 and 60K + 3 | the same | the same | none |

## B. A branch is left

On these no section starts and no body of another node starts, at any size. All but the count design need **S**. In every row `r = picker(detailed, arms)` is demanded, `arms/[1]` is an estimate, and one edit turns the picker to the estimate and changes what the branch `arms/[0]` reads.

| Design (scratch label; builder) | How it is made | Sizes | Plain | After γ | Flipped by |
|---|---|---|---|---|---|
| A costly node under a chain under a reader that leaves (S2; G `s2_deep_chain_under_leaving_reader`) | `arms/[0]` a chain of d cells over a costly node | d = 10 / 100 / 1,000 (depths 1, 2 and 3 are scenario 1 of the PRD, where sections are asserted and no figure) | 2d + 7, and the costly part runs once | 2d + 7, 0 sections, 1 body dropped before a costly step that nobody came for | **γ**. Main is one read deep, so it is expected to run the costly part at every depth but 1; not measured |
| N demanded readers leave one deep branch (S2xN, S2xN-wide; G `s2_times_n`) | the branch of depth M under N pickers `r_i = a_i + arms/[detailed]`, all demanded | (N, M) = (100, 100), (1,000, 100), (1,000, 1,000), (10,000, 1,000) | 2N + 2M + 5 | the same, 0 sections; bookkeeping steps linear in N and in M (2N + M + 1 as scratched) | **γ**. This design showed the whole pass at every wait: N times M |
| A branch left, then K entries decided one at a time (LEFT-CHAIN; C `left_chain`) | the branch of depth M under `r`, and a chain of K entries above the picker; `r` and the chain's top demanded | (K, M) = (100, 100), (1,000, 1,000), (10,000, 1,000) | 2K + 2M + 7 | the same; bookkeeping steps independent of K and linear in M (M + 5 as scratched) | **γ**. This design showed the scan at every decision: (K - 1) times M |
| Contract Example 7's shape (DECLARED-big, EX7-S; G `declared_big`, C `ex7_s_declared_sectioned`) | `arms/[0]` a cell over N calls, each declaring a costly child over its own input and reading it; the edit also changes the calls' source | N | 4N + 9, and N costly runs | 4N + 9, 0 sections, N call bodies dropped before a costly step | **γ** |
| A count changes under a branch left (COUNT-LEFT; C `count_under_a_left_branch`) | `arms/[0]` reads a count and declares and reads that many elements; the edit also raises the count by 10 | N | N + 19, and 10 element bodies | N + 9, 0 element bodies | **γ** |
| N stored reads under a branch left (STORE-N; C `store_reads_under_a_left_branch`) | `arms/[0]` reads N nodes that are in the store and not inherited, then a costly child; the edit also changes which nodes it reads | N | 2N + 12 touched, 2N + 11 store lookups, 1 costly run | the same touched and lookups, 0 costly runs, no body of the N nodes | **γ**. Pins the stated cost: one cheap part's reads are not bounded |

## C. A costly value waits, and its reader comes for it

Here the rule costs more than the plain walk. All need **S**.

| Design (scratch label; builder) | How it is made | Sizes | Plain | After γ | Target of δ | Flipped by |
|---|---|---|---|---|---|---|
| N readers of one costly value, answer alike (SAME-N; C `one_value_read_by_n`) | `v` costly over `g`, its answer unchanged by the edit; N parts over `[v, a_i]`; a demanded total | N | 3 | 2N + 5; `v`'s cheap part twice | N + c | γ pins 2N + c; **δ** |
| The same, answer changed (CHG-N, S1-big) | as above | N | 2N + 5 | 3N + 6 | 2N + c | γ pins; **δ** |
| K costly values under chains, alike (SAME-K; C `k_values_under_chains`) | K such values, each under a chain of depth d; one top | K, d = 3 and 30 | 2K + 1 | K(2d + 3) + 2; 2K body runs | K(d + c) | γ pins; **δ** |
| The same, changed (CHG-K) | as above | K (to 2,000 at d = 30) | 8K + 3 and 62K + 3 | 12K + 3 and 93K + 3 | the plain figure plus c per value | γ pins; **δ** |
| Parts over a clean chain and a costly value (S7q-big; G `s7q`) | S7 with `h` costly | N | 2N + 6 | 2N + 7 | not a target | a control; **ε** brings it to 2N + 6 |

The targets of δ are argued, not measured. The nearest measured figures are the kept version's: N + 4, 3N + 4, K(d + 2) + 2, the plain figure, and 2N + 5 for the control (CL 3.2).

## D. The repair of task #10926 beside something that waits

All need **S**. Two things are shown here. On the first three rows the repair's gain is lost while an entry waits below the model, unless waiting entries may be left out of "everything unresolved" (leaf ε's open question). The last row is a cost of the rule itself that the same question removes.

| Design (scratch label; builder) | How it is made | Sizes | Plain | After γ | After ε, waiting entries left out | After ε, waiting entries kept in | Flipped by |
|---|---|---|---|---|---|---|---|
| The model beside a branch that is left, the waiting node lowest (WAIT-WIDE; C `wait_wide`) | task #10926's model and a branch of depth 3 over a costly node under a picker `pick`; cells lift the parts above the costly node; `pick`, every part and `r` demanded; the edit changes `xin`, turns `pick` to the estimate and changes the costly node's source | N | N + 20 | N + 20 | 18 | N + 18 | **ε** |
| The same, the waiting node above the parts or above the whole model (two forms) | as above, with one lifting cell or none | N | N + 19, N + 18 | the same | 18 | 18 | **ε** |
| The same, the reader stays (WAIT-WIDE-wanted) | as the first row; the edit changes `xin` and the costly node's source and leaves `pick` | N | N + 18 | N + 21 | 19 | N + 19 | γ pins; **ε** |
| One body reads an untouched entry and a costly node in one read (READ-ALL, both orders; C `read_all`) | `x` reads `sel`, then `w` and a costly node in one `read_all`; a cell over `x` is `arms/[0]` of a reader `r` that leaves; N nodes `q_i` over `[w, a_i]`; `t` over them; `r` and `t` demanded; the edit turns `r` away and changes `sel` and the costly node's source | N | 11 | 2N + 13 | 10 | 2N + 12 | γ pins; **ε**. This is sentence R12 |

## E. The core's own bookkeeping

Counted by the counter leaf β adds ("bookkeeping steps"). Leaf α lands these designs asserting answers, and where it is meaningful entries touched; the bound on bookkeeping steps is added by the leaf named, which is the first that can show it: β for what main does today, γ for what only the rule's test at a costly step exercises.

| Design (scratch label; builder) | How it is made | Sizes | Bound on bookkeeping steps | Added by |
|---|---|---|---|---|
| Task #11524's shape | on the first snapshot a request demands N nodes, each of which runs a section and then reads a sibling; the second snapshot is the first with an unrelated input edited, and its request demands the same N paths, so each of its lookups joins a run; the first request is ended and its snapshot let go; drain | N = 100 / 1,000 / 10,000 | linear: the step from 1,000 to 10,000 adds at most ten times the step from 100 to 1,000 | **β**. Main is quadratic here (drain time 0.79 s at 250 to 208.8 s at 4,000, by the task's own record) |
| A request for K children, ended before any turn (WIDE-END, and with the demand replaced; C `wide_end`) | one request demands K children of a path s steps down; it is ended, or its demand replaced by nothing, before any turn | (K, s) = (1,000, 10), (1,000, 1,000), (10,000, 10) | linear in K and in s (2K + 2s + 1 as scratched) | **β** |
| K readers of a node that fails outside the inputs (FAIL-FAN; C `fail_fan`) | each reader reads a node that fails outside the inputs after one read, and the top of a chain of s | (K, s) = (100, 100), (1,000, 10), (1,000, 1,000) | linear (K + 2s + 3 as scratched) | **β** |
| Nothing waits, N paths demanded (S4, S7, S8, S9, WIDTH of group A) | as in group A | N | at most c per demanded path (2 as scratched) | **β** |
| A chain of D waiters over K costly steps (DEMANDED-CHAIN; C `demanded_chain`) | a node whose count goes from 0 to K under the edit, declaring and reading that many elements; a chain of D cells over it, the top demanded | (D, K) = (100, 100), (1,000, 100), (1,000, 1,000) | linear in D and in K (3D + 2K + 2 as scratched; the walked test cost D squared over two) | **γ** |
| One node awaited by N waiters and one request (FAN-IN; C `fan_in`) | `x` declares T costly children; `d` and N cells `b_i` read `x`; a fan reads every `b_i`; `top = if sel then fan else est`; the edit changes what `x` declares and turns `top` away; the second snapshot asks `top` and `d` | (N, T) = (100, 10), (1,000, 10), (1,000, 100) | linear in N and in T; each b_i's cheap part is filed again and its read of x waits on x's run | **γ** |

## F. Added by the review of this plan

Not scratched, and their bounds are argued. Each guards one leaf against a fault a critic traced by hand.

| Design | How it is made | What it holds | Leaf |
|---|---|---|---|
| A reader that reads a changed value and then a waiting one | `r2` reads `a` (changed) and then `w` (waiting); its new answer does not read `w` and comes out alike; M readers of `r2` under a demanded total | 2M + c; constant after δ | α lands it; γ and δ assert it |
| A declaration that depends on a reader of a waiting value | `w` costly over `s`; `r` reads `w`; a call `d` reads `r`, declares a child `c` from `r`'s value and reads it; `c` reads an input `z`; a demanded top reads `d`; one edit changes `s` and `z` so that `d` declares `c` otherwise | Every answer equals a fresh core's | α lands it; γ and δ assert it |
| A reader of a waiting value that gains a second reason | `r` reads `[w, b]`; `w` costly and waiting; `b` is answered again for another demanded path while a section runs, and comes out changed after `r` was held back; then `w` is pulled by a demanded reader and comes out alike | Every answer equals a fresh core's | α lands it; δ asserts it |
| A reader of two waiting values | `r` reads `w1` and `w2`, both costly and waiting; a demand added during the walk pulls `w1`, which comes out alike; nobody comes for `w2` | Every answer equals a fresh core's; `r` is not confirmed | α lands it; δ asserts it |
| N changed children of a declarer nobody demands, under a reader that stays | a call `d` declares N children, each over an input the edit changes so that its answer changes; a demanded top reads `d` | After γ, touched within a constant per child of the plain walk's figure, and no child or declarer re-checked or resolved twice beyond that | α lands it; γ asserts it (PRD decision D4) |
| N children of one declarer, changed, each answering alike | a call declaring N children, each over its own edited input, each answer coming out the same | Bookkeeping steps counted. Main's test of a declarer reads the declarer's earlier reads once per such child, which is expected to cost about N squared over two steps that no counter sees today | β counts it and pins what it finds to task #11140 |
