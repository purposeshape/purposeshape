# Solving on the core: the catalogue of behavioural models

**Status:** frozen on the landing of task #11834, which turned its 51 entries into files. Four are carried by the existing entries of Last part A that the catalogue calls "same" for every root (`unknown-decided-beside-part-broken-whatever-it-is` by `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown`, `undetermined-presence-left-out-of-solve` by `unknowns/undetermined-presence-in-solve-left-open`, `recursion-levels-count-for-outer-unknown` by `unknowns/solve-across-recursive-instance-left-open`, `structure-controlled-by-same-solve-unknown` by `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open`), one by `braces/braces-constructor-argument-auto-rejected` (`braces-constructor-auto-stays-compile-error`), and the other 46 are files of their own under the eight `solve-*` themes, named for this document's parts. Beside them, `solve-searches/discrete-and-real-unknowns-in-one-part-money` carries the second mixed fixture that "Models of the documents not carried" names. The maintained copy is `crates/reify-eval-instances/tests/corpus/`: one `<name>.ri` and one `<name>.toml` per entry in its theme's directory. Edit those files, never this document. The frozen version is of 2026-12-13: two critic rounds on the plan and the specification, and the rulings Leo gave the plan session on 2026-12-13 (two in its first dialog, three in its second, and two with his approval of the plan in its third), are behind it.

**What this is.** Each entry is a small `.ri` source and the answers it must give, by path, when solving runs on the new evaluation engine (`crates/reify-eval-core`, with the instance kinds of `crates/reify-eval-instances`). Leo ruled on 2026-12-12 how solving's meaning is settled: "By building the reference (Recommended)". The option as put to him: "The plan's first deliverables are the specification as a document, marked provisional, and a reference solver that only tries listed candidates through the engine. Every model of this sitting is a test of both." So every entry tests two things: the provisional specification `docs/solve-specification.md` ("specification 2.1" below means its section 2.1; "specification 2.2, 'Second', case 2" means the second numbered case under the paragraph "Second" of its 2.2; "specification 1, 'Link'" means the word "Link" of its Part 1), and whichever solver the entry's words name (the plan's section 5.6). A wrong expected answer here becomes a wrong test: a leaf that believes one is wrong disputes it and never edits it (the plan's section 6).

**Where the entries came from.** One entry per distinct model shown to Leo in the design session of 2026-12-08 to 2026-12-13, or stated in its documents, with variants folded into one entry as several roots; then models for kinds of problem the plan's section 5.12 builds that the session had no model for; then models the revised plan and specification name, and two from older tasks (#7632; #6572's first case is carried by an existing corpus entry, listed at the end). Answers are under every ruling up to and including the five of 2026-12-13. Provenance: the design session's files are on the workstation in `/home/leo/.claude/spawn-briefs/reify-solve-design-2026-12-08/`, and below they are "the sitting" (`SITTING.md`, its questions with their models), "the addendum" (`ADDENDUM-2026-12-09.md`), "the design draft" (`SEMANTICS.md`, third draft, which the specification replaces) and "the rulings" (`RULINGS.md`, Leo's words); the first draft of this catalogue was written by the plan session's models seat on 2026-12-13, brought to this form by its catalogue seat the same day, and revised by a second catalogue seat after the second dialog of 2026-12-13 and the revision of the plan and the specification.

## How to read an entry

- **Tests:** the behaviour, in one sentence.
- **From:** where the model appears. A model that appears in several places is one entry.
- **Rests on:** the ruling, quoted from the rulings with the date of the dialog and the option Leo picked, or PROPOSED naming the open point.
- **Basis:** RULED: this model with this answer was shown to Leo in an option he picked. FOLLOWS: not shown, derived from his rulings or from a ruled statement of the specification. PROPOSED: the answer rests on a statement the specification marks PROPOSED, on its Part 5 (open), on the plan's own mechanism or decisions, or on the objectives design (task #11678). Where roots or rows differ, the basis is given for each.
- **Answers:** path and expected answer. Path forms are the corpus's own (`Asm/constraint[0]`, `Asm.a/braces/constraint[0]`, `AsmV.d/made[0]/constraint[0]`, `Asm/auto[a.len]` for an unknown written at a use site, `Asm/summary`, `Asm/solves` for an instance's planning node). Answer words: a value with its unit; a decision (the plan's 5.8): "decided" (with what the decision carries where the entry pins it: which case of specification 2.2 gave its terms, a note, a warning), "no value fits" (`value undefined (no value fits: ...)`), "not unique" (two best candidates shown), "none found" (with what stopped the search: a setting and its value; the edge of the range setting and the bound that is missing; or that no search has candidates for an unknown of its type), "presence undetermined"; a verdict satisfied, violated, undetermined or absent; a solve's failure "cycle", "blocked" or "not built yet" (with the kind or the objectives, and the owning task); a compile error. "open" means no ruling or specification text gives the answer; the owner is named. A real value is exact for the reference; a row that a search must answer says "with the searches, within the tolerance the search states" (specification Part 3, "Real values").
- **Under the option not picked:** the answers the options Leo turned down gave, where the documents state them.
- **Candidates:** the lists a reference solver tries in every combination (the plan's 5.6, step 1). **yes**: the reference, run on these lists, gives the expected answer AND that answer is the definition's over the whole domain for a reason that needs no comparison with an unlisted real value (every unknown discrete and listed exhaustively; a cycle met before any trial; a real value that is the only point meeting a set of `==` exactly; or every value turned down for a reason visible in the source). **no: real-valued**: the answer is a best point over a continuum (the middle, an objective, `==` closeness at an inequality's bound, a value just inside a strict bound, or "none found" at the edge of the range); the list given is illustrative and reproduces the answer only because it contains it, and where no list can reproduce it none is given and the entry runs with the searches only. **no: other reason**: otherwise, with the reason. An entry's line says yes, partly (roots differ), or no.
- **Needs:** the words of the plan's section 12.2 that the entry needs before it can run, each owned by one leaf. The rule:
  - `counts` (leaf γ₁): the answer turns on which constraints count for an unknown, what an objective's terms tie, or which unknowns fall into one part (specification 1, "Counts", "Link" and "Part"; the plan's 5.3).
  - `gap-origins` (γ₂): the answer turns on whether a part's unknowns can affect the cause of an undetermined verdict, or of an objective that cannot be evaluated, so that a candidate is turned down or the constraint is left out (specification 2.1; Part 5 point 4).
  - `groups` (δ): the entry pins an instance's groups; or a failure "not built yet" that planning gives a kind of problem the plan's 5.12 does not build; or a failure at the planning node of an instance with no unknown of its own (the plan's 5.4); or the report for a loop, which is built at the report node δ declares.
  - `measure` (ε₁): the answer reads a term of an objective under a trial, or compares fitting candidates by how far a constraint is from holding (an `==` met as closely as possible, specification 2.2, "First"; the default's slacks, "Third"); and every entry that needs `real-search`, `default-search`, `cost-forms` or `mixed-search`, whose search takes its cost from the measures (the plan's 5.6).
  - `reference` (ε₂): the entry lists candidates and is run with the reference.
  - `objective` (ζ): the answer rests on which terms a part is compared by: a written objective, the default (the middle), a refusal of objectives, `auto(free)`, the terms of a sum, or the note for a container's objective (specification 2.2, "Second" and "Third"; 2.3; 2.6).
  - `solve-report` (η): the entry pins what a decision or a failure carries beyond its class (the plan's 5.8): the constraints a "no value fits" names, the two candidates "not unique" shows, an inner solve's reason, which case gave a decided value's terms, a note or a warning, what stopped a search that answered "none found", the report for a loop, the decision "presence undetermined". A refusal's failure and the objectives it names are leaf ζ's signal, not this word's.
  - `settings` (ι): the entry sets a setting of the plan's 5.10, or its answer names one.
  - `discrete-search` (κ₂), `real-search` (λ), `default-search` (μ), `cost-forms` (ν), `mixed-search` (ξ), `nested-point` (τ): the searches must answer the entry's unknowns with no candidates listed: discrete unknowns, or an unknown of another type (the value an `==` pins, or "none found"); real unknowns by fitting, a written objective or `==` closeness, with a value just inside a strict bound and "none found" at the edge of the range setting; a real answer that is the middle, or the verdict over real numbers on whether an unknown has the same value in every best candidate; the cost forms of the language specification's 10.8; discrete and real unknowns in one part; a nested point that trying values cannot find. A search's word gates the run with the searches (the plan's 5.11: "An entry is also run with the searches when it needs a search's word, with its candidates ignored").
  - `geometry` (the instance plan's word, task #10611): the entry waits for the geometry and compute kinds. It is not a word of the plan's 12.2: its leaf υ, which waits on those kinds, has no word of its own.
  - Every word of a leaf whose behaviour the answer turns on is listed, even where the plan's order (its 12.3) already puts that leaf before another listed word's. An entry that needs none of these words says so.
- **Existing entry:** the corpus entry under `crates/reify-eval-instances/tests/corpus/` that carries this model: "same" (its `.ri` holds that root's definitions with the same constraints), "related" (a closely related entry only), or "none".
- **Parse:** every source below was written to `/tmp/prd-gate-fixtures/solve-catalogue-2/<nn>-<name>.ri` (`<nn>` the entry's place in this document) and parsed by `tree-sitter parse --quiet` from `tree-sitter-reify/`, after `scripts/tree-sitter-generate.sh` reported "up to date", with the session-isolated cache of `.claude/skills/prd/references/grammar-gate.md`. A probe with a deliberate syntax error exited 1. Parsing is the grammar only: whether a source compiles is the leaf's to check, and entries say where that is in doubt.

## Counts

Rule: one entry per distinct model; models with no source and no stated answer are not counted (they are listed at the end). A root is a structure definition of an entry's source that no other definition of that source names.

- Entries: 51: the 41 of the first catalogue seat's version, none removed (`best-not-attained-is-not-built-yet` became `objective-on-a-strict-bound-decided-just-inside`, and `part-objective-follows-unknown-moved-to-use-site` became `use-site-objective-through-a-let`, which the specification names), and 10 added (`counting-constraint-that-fails-blocks-the-solve` and `real-answer-near-zero`, which the second critic's findings asked for, and `left-out-constraint-still-ties`, `written-objective-on-a-bounded-unknown`, `objective-to-an-unbounded-side-finds-none-naming-the-range`, `container-objective-does-not-reach-child-unknown`, `objective-leaves-a-part-untouched`, `unknown-of-a-type-with-no-candidates`, `cost-robustness-tradeoff-sweeps-from-cost-to-middle`, `floored-cost-objective-on-a-feasible-region-is-not-no-value`). Roots: 83 (a root by the rule above, counted from the sources).
- Basis, by the entry's first-listed basis: RULED 28, FOLLOWS 14, PROPOSED 9.
- Reference can run, by entry: yes on every root 21; partly (some roots yes, others not) 5; no: real-valued 18; no: other reason 7.
- Existing corpus entry, by the entry's first-listed relation: same model for at least one root 12; a related entry only 7; none 32.
- Parse: 51 of 51 fixtures exit 0, and no `ERROR` or `MISSING` node in any parse tree; the probe with a deliberate syntax error exited 1 with two such nodes.

| Need | Built by | Entries |
|---|---|---|
| `counts` | γ₁ | 23 |
| `gap-origins` | γ₂ | 9 |
| `groups` | δ | 4 |
| `measure` | ε₁ | 40 |
| `reference` | ε₂ | 38 |
| `objective` | ζ | 27 |
| `solve-report` | η | 22 |
| `settings` | ι | 2 |
| `discrete-search` | κ₂ | 8 |
| `real-search` | λ | 39 |
| `default-search` | μ | 10 |
| `cost-forms` | ν | 3 |
| `mixed-search` | ξ | 2 |
| `nested-point` | τ | 1 |
| `geometry` (the instance plan's word) | task #10611; leaf υ | 1 |
| none of these | runs today | 1 |

An entry is counted once under each word it lists. Last part B gives the words of the eleven existing entries that carried `solve-real`; they are not counted here.

---

## Part 1. Which constraints count

### unknown-decided-beside-part-broken-whatever-it-is

- Tests: a part whose constraint fails whatever the unknown is leaves the unknown its value, with the fault reported, in the sub form and the value form alike.
- From: sitting Q1 model A (the 1 December pair); design draft, table row 1; rulings, "By building the reference" (shown: "20 mm with the fault reported").
- Rests on: Q1, dialog of 2026-12-08: Leo picked "By source, per constraint (Recommended)". The option: "A part broken for a reason the unknown cannot affect leaves the unknown its value, with the fault reported." Shown with it: "both forms `u` = 20 mm with `Plate`'s constraint violated".
- Basis: RULED (values, the plate's verdicts). FOLLOWS (the summaries).
- Today: on the instance layer's test solver, the sub form answers 20 mm with one violated constraint and the value form leaves `u` with no value (sitting Q1; rulings, "What was measured", branch `task/solve-design-trial-cost`).
- Needs: counts, measure, reference, real-search

```ri
structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }
structure def AsmS  { let u : Length = auto   constraint u == 20mm   sub d : Plate { t = u }   constraint self.d.t <= 30mm }
structure def AsmV  { let u : Length = auto   constraint u == 20mm   let d = Plate(t: u)      constraint d.t <= 30mm }
```

| Path | Expect |
|---|---|
| AsmS.u | 20 mm (decided); with the searches, within the tolerance the search states |
| AsmS.d/constraint[0] | violated |
| AsmS/constraint[0] | satisfied |
| AsmS/constraint[1] | satisfied |
| AsmS/summary | violated 1, undetermined 0, failed 0 |
| AsmV.u | 20 mm (decided); with the searches, within the tolerance the search states |
| AsmV.d/made[0]/constraint[0] | violated |
| AsmV/summary | violated 1, undetermined 0, failed 0 |

- Under the option not picked: by source, a whole instance at a time: no value in both forms, the report names `Plate`'s `w >= 2mm`. By what the trial used: 20 mm, one violated (sitting Q1 table).
- Candidates: yes. `AsmS.u`: 10mm, 20mm. `AsmV.u`: 10mm, 20mm. (10 mm breaks `u == 20mm`; 20 mm meets it exactly.)
- Existing entry: same, `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown` (same source; it pins the plate's verdicts and `AsmV.u` same-as `AsmS.u`, and holds `u` and both summaries open for #10610; Last part A gives them).
- Parse: exit 0.

### owner-fault-independent-of-unknown-does-not-count

- Tests: a constraint written in the owner that fails whatever the unknown is does not count for it.
- From: sitting Q1 ("The same failing constraint written in the owner itself (pinned and passing today) gives 20 mm with one violated under every option").
- Rests on: Q1, 2026-12-08, "By source, per constraint (Recommended)" (quoted above). This model was not among those shown.
- Basis: FOLLOWS.
- Needs: counts, measure, reference, real-search

```ri
structure def Asm {
    param w : Length = 1mm
    constraint w >= 2mm
    let x : Length = auto
    constraint x == 20mm
}
```

| Path | Expect |
|---|---|
| Asm.x | 20 mm (decided); with the searches, within the tolerance the search states |
| Asm/constraint[0] | violated |
| Asm/constraint[1] | satisfied |
| Asm/summary | violated 1, undetermined 0, failed 0 |

- Under the option not picked: the same under all three options (sitting Q1).
- Candidates: yes. `Asm.x`: 10mm, 20mm.
- Existing entry: same, `unknowns/trial-independent-violation-does-not-bear` (same source and answers; pinned). No new file is needed; leaf α may keep it as the carrier and add this entry's words.
- Parse: exit 0.

### constraint-violated-at-every-value-still-counts

- Tests: a constraint that reads the unknown and cannot be changed by it still counts, so it takes the unknown's value away.
- From: sitting Q1 model C; design draft, table row 2; rulings, "By building the reference" (shown: "no value fits"); specification Part 5 point 3 (its nearest model: a constraint that counts and fails whatever the unknown is).
- Rests on: Q1, 2026-12-08, "By source, per constraint (Recommended)". Shown with it: "`x == 20mm` beside `x - x >= 1mm`, no value, the report names `x - x >= 1mm`".
- Basis: RULED (value, report). FOLLOWS (verdicts and summary, from F3, 2026-12-09: "the solve answers a value giving each unknown its own decision or its own reason").
- Needs: counts, measure, reference, solve-report, real-search

```ri
structure def Asm { let x : Length = auto   constraint x == 20mm   constraint x - x >= 1mm }
```

| Path | Expect |
|---|---|
| Asm.x | value undefined (no value fits); the report names `x - x >= 1mm` |
| Asm/constraint[0] | undetermined |
| Asm/constraint[1] | undetermined |
| Asm/summary | violated 0, undetermined 2, failed 0 |

- Under the option not picked: no value under options 2 and 3 too (sitting Q1).
- Candidates: yes. `Asm.x`: 10mm, 20mm. Both are turned down; that every real value is turned down is visible in the source (`x - x` is 0 mm).
- Existing entry: none.
- Parse: exit 0.

### guard-the-unknown-controls-removes-a-broken-part

- Tests: a broken part that exists only while the unknown is small counts for the unknown through its guard, so the solve moves the unknown to where the part is absent.
- From: sitting Q1 model E.
- Rests on: Q1, 2026-12-08, "By source, per constraint (Recommended)". Shown with it: "a broken `Fan` that exists only while `x < 10mm`, under `minimize x` over 1 to 20, `x` = 10 mm with the fan absent".
- Basis: RULED.
- Needs: counts, measure, reference, objective, real-search

```ri
structure def Fan { param w : Length = 1mm   constraint w >= 2mm }
structure def Asm { let x : Length = auto   constraint x >= 1mm   constraint x <= 20mm   minimize x
                    sub fan : Fan where x < 10mm }
```

| Path | Expect |
|---|---|
| Asm.x | 10 mm (decided); with the searches, within the tolerance the search states |
| Asm.fan | absent |
| Asm/summary | violated 0, undetermined 0, failed 0 |

- Under the option not picked: 10 mm under options 2 and 3 (sitting Q1).
- Candidates: no: real-valued (`minimize x` at the edge the guard makes). Illustrative: `Asm.x`: 5mm (fan present, `w >= 2mm` violated: turned down), 10mm, 15mm.
- Existing entry: related, `guards-and-presence/guard-reads-own-solved-unknown` (a guard reading the owner's own unknown; no broken part).
- Parse: exit 0.

### owner-constraint-on-child-decision-counts

- Tests: a constraint of the owner that reads what a child decides, where the child is given the unknown, counts through the child's own solve.
- From: sitting Q1 model F.
- Rests on: Q1, 2026-12-08, "By source, per constraint (Recommended)". Shown with it: "a constraint on what a child decides (`k == 100mm - len`, the parent's `k <= 40mm`), `u` = 60 mm and `k` = 40 mm".
- Basis: RULED.
- Needs: counts, measure, reference, objective, real-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k == 100mm - len }
structure def Asm  { let u : Length = auto   constraint u >= 1mm   constraint u <= 99mm   minimize u
                     sub a : Beam { len = u }   constraint self.a.k <= 40mm }
```

| Path | Expect |
|---|---|
| Asm.u | 60 mm (decided); with the searches, within the tolerance the search states |
| Asm.a.k | 40 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |
| Asm/constraint[2] | satisfied |
| Asm.a/constraint[0] | satisfied |

- Under the option not picked: 60 mm and 40 mm under options 2 and 3 (sitting Q1).
- Candidates: no: real-valued (`minimize u` at the edge `k <= 40mm` makes). Illustrative: `Asm.u`: 50mm (then `k` = 50 mm, violated: turned down), 60mm, 70mm; `Asm.a.k`: 30mm, 40mm, 50mm (the inner list must hold `100mm - u` for each listed `u`).
- Existing entry: related, `unknowns/owner-constraint-bears-through-child-solve` (same `Beam`; the parent there writes `len = auto` at the use site and `self.a.k == 40mm`, no objective; pins 60 mm and 40 mm).
- Parse: exit 0.

### owner-constraint-reads-child-member-the-unknown-cannot-affect

- Tests: the relation "can affect" is precise to a member of a child: an owner's constraint that reads a member of the child the unknown cannot reach does not count for the unknown, beside one that reads a member it can reach, in the sub form and the value form alike.
- From: the plan's 5.3 ("It is precise to a member of a written instance, so that `self.d.w` and `self.d.t` differ"). The source is the pair of `unknown-decided-beside-part-broken-whatever-it-is` with the owner's constraint `self.d.w >= 2mm` added.
- Rests on: PROPOSED. Q1, 2026-12-08, "By source, per constraint (Recommended)" ("A constraint counts if the source lets the unknown affect it") says what counts; how precise the source relation is, member or whole instance, is the plan's 5.3 and is settled by building ("The exact pass is settled by building it under the models").
- Basis: PROPOSED.
- Needs: counts, measure, reference, real-search

```ri
structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }
structure def AsmS  { let u : Length = auto   constraint u == 20mm   sub d : Plate { t = u }   constraint self.d.t <= 30mm   constraint self.d.w >= 2mm }
structure def AsmV  { let u : Length = auto   constraint u == 20mm   let d = Plate(t: u)      constraint d.t <= 30mm   constraint d.w >= 2mm }
```

| Path | Expect |
|---|---|
| AsmS, constraints that count for `u` | `AsmS/constraint[0]`, `AsmS/constraint[1]`; not `AsmS/constraint[2]`, not `AsmS.d/constraint[0]` |
| AsmS.u | 20 mm (decided); with the searches, within the tolerance the search states |
| AsmS/constraint[2] | violated |
| AsmS.d/constraint[0] | violated |
| AsmS/summary | violated 2, undetermined 0, failed 0 |
| AsmV, constraints that count for `u` | `AsmV/constraint[0]`, `AsmV/constraint[1]`; not `AsmV/constraint[2]`, not `AsmV.d/made[0]/constraint[0]` |
| AsmV.u | 20 mm (decided); with the searches, within the tolerance the search states |
| AsmV/constraint[2] | violated |
| AsmV/summary | violated 2, undetermined 0, failed 0 |

- Under a relation precise only to a whole instance: `self.d.w >= 2mm` would count, being violated at every candidate it would turn every candidate down, and `u` would have no value fits in both forms, the report naming it. That is the difference the entry exists to catch.
- Candidates: yes. `AsmS.u`: 10mm, 20mm. `AsmV.u`: 10mm, 20mm.
- Existing entry: none.
- Parse: exit 0.

### instance-made-through-function-value-taken-whole

- Tests: where the source cannot tell what an instance is given (it is made through a function value), every constraint inside it counts, so a fault the unknown cannot affect takes the unknown's value away.
- From: sitting Q1, "What each costs", option 1 ("Where the source cannot tell (an instance made through a function value) the constraint counts, so there, and only in a design that already has a fault the unknown cannot affect, the value form can answer "no value" where the sub form answers a value."); rulings Q1, "Also shown"; specification 1, "Counts" ("Where the source cannot tell (an instance made through a function value), it counts"). The source is the models seat's: the documents give the rule and no source.
- Rests on: Q1, 2026-12-08: "Also shown: an instance made through a function value is taken whole."
- Basis: FOLLOWS (the statement was shown; the model and its answer were not).
- Needs: counts, measure, reference, solve-report, real-search

```ri
structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }
structure def AsmF {
    let u : Length = auto
    constraint u == 20mm
    let mk = |v : Length| Plate(t: v)
    let d = mk(u)
    constraint d.t <= 30mm
}
```

| Path | Expect |
|---|---|
| AsmF.u | value undefined (no value fits); the report names `Plate`'s `w >= 2mm` |

- Under the option not picked: not stated.
- Candidates: yes. `AsmF.u`: 10mm, 20mm. Both are turned down (20 mm by the plate's `w >= 2mm`, which counts).
- Existing entry: none.
- Parse: exit 0. Compile not checked: no tracked `.ri` calls a `let`-bound lambda by name. If `mk(u)` does not compile, the nearest form is a built-in applying the lambda, as `made-instances/instances-made-via-function-and-lambda-counted` does with `generate`.

### instance-made-behind-named-function

- Tests: the pass behind "counts" reads through a named user function that makes the instance, so the value form made by a call answers as the constructor form does.
- From: sitting Q1, the list headed "Settled by building, not by this ruling", whose tests include "A behind a named function"; the plan's 5.3. The source is the models seat's.
- Rests on: PROPOSED. The plan's 5.3: "through a named function the pass reads the function's body, so an inline call and a wrapped one answer alike, as the entry `made-instances/inline-or-wrapped-constructor-same-answer` already requires". The sitting and specification 1, "Counts", name only a function value as a place "the source cannot tell".
- Basis: PROPOSED.
- Needs: counts, measure, reference, real-search

```ri
structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= 2mm }
fn mk(v : Length) -> Plate { Plate(t: v) }
structure def AsmN {
    let u : Length = auto
    constraint u == 20mm
    let d = mk(u)
    constraint d.t <= 30mm
}
```

| Path | Expect |
|---|---|
| AsmN.u | open in the design session's documents. If the pass reads through the named function: 20 mm with the plate violated (as `AsmV` of `unknown-decided-beside-part-broken-whatever-it-is`; with the searches, within the tolerance the search states). If it treats the call as opaque: no value fits (as `AsmF`). The plan's 5.3 proposes the first; leaf γ₁ settles it by building, and α pins 20 mm only if γ₁'s pass reads through |
| AsmN.d/made[0]/constraint[0] | violated (under either reading: `w` is 1 mm whatever `t` is) |

- Candidates: yes. `AsmN.u`: 10mm, 20mm.
- Existing entry: related, `made-instances/inline-or-wrapped-constructor-same-answer` (the same function `mk`, with no fault in the plate).
- Parse: exit 0.

## Part 1. What cannot be evaluated

### missing-root-parameter-constraint-left-out

- Tests: a constraint that counts and cannot be evaluated because a root parameter has no value is left out; the unknown takes the value the rest gives, and the constraint is reported undetermined.
- From: sitting Q2 models P, P-forced, P-min; addendum F1 table row 1; design draft, table row 3; rulings, "By building the reference" (shown: "7.5 mm").
- Rests on: Q2, dialog of 2026-12-08: Leo picked "Decide from the rest". The option: "The constraint is left out of the choice, the unknown takes the value the others give, and the constraint is reported undetermined. Your 26 November text applies unchanged, so under the partial flag `build` goes ahead with that value." Shown: "`t` = 7.5 mm with the stress constraint undetermined; with `t == 5mm` in place of the bounds, 5 mm; with `minimize t` added, 3 mm". F1, 2026-12-09, shown again: "the `Bracket` with `load` missing, 7.5 mm with the stress constraint undetermined".
- Basis: RULED. The 7.5 mm is the middle, whose exact definition is the objectives design's (task #11678; specification 2.2, "Third", PROPOSED); on this one-unknown, two-bound problem every reading of "the middle" gives 7.5 mm, and the stress constraint, being left out, has no slack there.
- Needs: counts, gap-origins, measure, reference, objective, real-search, default-search

```ri
structure def Bracket {
    param load : Force
    param t : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    constraint load / (t * 20mm) <= 200MPa
}
structure def BracketForced {
    param load : Force
    param t : Length = auto
    constraint t == 5mm
    constraint load / (t * 20mm) <= 200MPa
}
structure def BracketMin {
    param load : Force
    param t : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    constraint load / (t * 20mm) <= 200MPa
    minimize t
}
```

| Path | Expect |
|---|---|
| Bracket.t | 7.5 mm (decided); with the searches, within the tolerance the search states |
| Bracket/constraint[2] | undetermined (cause: `load` has no value) |
| Bracket/summary | violated 0, undetermined 1, failed 0 |
| Bracket, `check` | fails; with the partial flag, passes (undetermined only because a root parameter has no value) |
| BracketForced.t | 5 mm (decided); with the searches, within the tolerance the search states |
| BracketMin.t | 3 mm (decided); with the searches, within the tolerance the search states; `build` under the flag goes ahead with it |

- Under the option not picked: withhold. `t` has no value, with "`t` was not chosen: `load / (t * 20mm) <= 200MPa` cannot be evaluated because `load` has no value. Without it `t` would be 7.5 mm"; for the forced form "without it `t` would be 5 mm"; for the minimized form "without it `t` would be 3 mm" (sitting Q2 table).
- Candidates: partly. `BracketForced.t`: yes, 4mm, 5mm. `Bracket.t` and `BracketMin.t`: no: real-valued. Illustrative: 3mm, 7.5mm, 12mm. A 1 mm grid from 3 mm to 12 mm makes the reference answer `Bracket.t` "not unique" with 7 mm and 8 mm shown (specification Part 4), which is not the definition's answer.
- Existing entry: none.
- Parse: exit 0.

### conditional-constraint-left-out-where-undetermined

- Tests: a constraint that is violated at some candidates and undetermined at others for a cause the unknown cannot affect turns down the first and is left out at the second.
- From: addendum F1 table, last two rows; specification Part 5 point 1 (which names this entry).
- Rests on: `BracketElseFalse`: F1, dialog of 2026-12-09, Leo picked "Turned down (Recommended)": "An undetermined constraint turns the candidate down where the unknown can affect where the gap starts (the source relation of question 1); otherwise it is left out, as you ruled on question 2." `BracketElseTrue`: PROPOSED, specification Part 5 point 1 ("A candidate under which a constraint is left out, against one that satisfies it"), listed with F1 as "Also shown as left to building: "whether a candidate that satisfies everything beats one under which a constraint is left out.""
- Basis: FOLLOWS (`BracketElseFalse`); PROPOSED (`BracketElseTrue`).
- Needs: counts, gap-origins, measure, reference, objective, default-search

```ri
structure def BracketElseFalse {
    param load : Force
    param t : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    constraint load / (t * 20mm) <= 200MPa
    constraint if t > 5mm then load <= 100N else false
}
structure def BracketElseTrue {
    param load : Force
    param t : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    constraint load / (t * 20mm) <= 200MPa
    constraint if t > 5mm then load <= 100N else true
}
```

| Path | Expect |
|---|---|
| BracketElseFalse.t | 7.5 mm (decided): candidates up to 5 mm are turned down (violated); above, the constraint is left out; with the searches, within the tolerance the search states |
| BracketElseFalse/constraint[3] | undetermined |
| BracketElseTrue.t | PROPOSED 7.5 mm, as specification 2.1 is written (every `t` from 3 mm to 12 mm fits); with the searches, within the tolerance the search states. Preferring a candidate that satisfies everything would give 5 mm (specification Part 5 point 1) |
| BracketElseTrue/constraint[3] | undetermined at 7.5 mm (satisfied at 5 mm under the other reading) |

- Under the option not picked: F1's option B gives the same on both rows (addendum F1 table).
- Candidates: no: real-valued (the middle). Illustrative: 4mm (`ElseFalse`: violated, turned down; `ElseTrue`: satisfied), 5mm, 7.5mm, 12mm. Note: the middle here is taken over `t >= 3mm` and `t <= 12mm`; an inequality that is left out has no slack (specification 2.2, "Third"), and how the middle treats the `if` constraint's inner `t > 5mm` where the constraint is satisfied is not said (specification Part 5 point 7); taking it as a bound would not move 7.5 mm.
- Existing entry: none.
- Parse: exit 0.

### left-out-constraint-still-ties

- Tests: a constraint left out because of a cause no unknown can affect still ties the unknowns it reads into one part, so an unknown with no value that fits takes the other's value away.
- From: specification Part 5 point 2 (which names this entry) and Part 1, "Link"; the plan's decision D11 item 4. The source is the plan session's.
- Rests on: PROPOSED. Specification 1, "Link": "PROPOSED, and open (Part 5, point 2): a constraint that is left out (2.1) is still a link." The split by absence is ruled (2026-12-10, Part 3's smaller points, "2-4 LGTM": "a solve leaves out what is absent, solves each part that is then independent on its own"); a constraint left out is not absent, and no ruling says whether it ties.
- Basis: PROPOSED.
- Needs: counts, gap-origins, measure, reference, solve-report, real-search

```ri
structure def Tie {
    param load : Force
    let a : Length = auto
    let b : Length = auto
    constraint a >= 5mm
    constraint a <= 3mm
    constraint b == 7mm
    constraint load / (a * b) <= 200MPa
}
```

| Path | Expect |
|---|---|
| Tie.a | value undefined (no value fits: `a >= 5mm` and `a <= 3mm`) |
| Tie.b | value undefined (no value fits: one part with `a`, tied by `load / (a * b) <= 200MPa`, which is left out and still a link) |
| Tie/constraint[3] | undetermined (cause: `load` has no value) |

- Under the alternative (specification Part 5 point 2: a constraint left out under every candidate is no link): `a` and `b` are two parts, `Tie.a` the same, `Tie.b` 7 mm (decided).
- Candidates: yes. `Tie.a`: 2mm, 4mm, 6mm; `Tie.b`: 6mm, 7mm. Every candidate is turned down by `a`'s contradiction, visible in the source.
- Existing entry: none.
- Parse: exit 0.

### counting-constraint-that-fails-blocks-the-solve

- Tests: a constraint that counts for an unknown and answers a failure, for a cause the unknown cannot affect, blocks the solve; it is not counted as turning every candidate down.
- From: the plan's decision D10 and 5.5 step 5; specification 2.1. Found by the second critic: before it, the two documents gave three answers.
- Rests on: third dialog of 2026-12-13: Leo picked "Blocked (Recommended)". The option: "The solve answers the failure "blocked", naming `blank` and its failure. `x` has no answer, and what reads `x` is blocked. A failure is contagious everywhere else in the engine: what reads a failed thing is blocked." Shown on this model.
- Basis: RULED.
- Needs: counts, gap-origins, reference, solve-report

```ri
structure def S {
    param x : Length = auto
    let blank = box(10mm, 10mm, 10mm)
    constraint x >= 3mm
    constraint x <= 9mm
    constraint x * 100mm * 1mm <= volume(blank)
}
```

- Note on the source: the model needs a cell that answers a failure for a cause `x` cannot affect. `blank` is a geometry member, and on a host that supplies no geometry kinds it answers the failure `no-kind-supplied` (the instance plan's scenario G1). That is the corpus host until task #10611 lands, and it is the case of every tracked solve with a constraint over a shape until then. When the geometry kinds are supplied, the plan's leaf υ moves this entry onto a member of a stand-in kind that fails, so that what it tests does not go away.

| Path | Expect |
|---|---|
| S.blank | failure `no-kind-supplied` (today) |
| S.x | failure "blocked", naming `blank` and its failure (as written) |
| S/constraint[0], S/constraint[1] | blocked: they read `x` |
| S/constraint[2] | blocked by the failure of `blank` |
| S/summary | failed counts `x`'s solve |

- Under the option not picked ("Left out, and reported"): the third constraint is left out and its fault reported; `S.x` is 6 mm, the middle of 3 mm to 9 mm.
- Candidates: yes for the answer as written (no candidate is ever judged). `S.x`: 4mm, 6mm.
- Existing entry: none.
- Parse: exit 0.

### undetermined-presence-left-out-of-solve

- Tests: an unknown and a constraint whose presence is undetermined for a cause no unknown can affect are left out; the rest decides the other unknown.
- From: sitting Q2 model G (the corpus entry, open); specification 2.3, its last paragraph ("One more case", which names this entry).
- Rests on: Q2, 2026-12-08, "Decide from the rest" (quoted above); F1, 2026-12-09, "Turned down (Recommended)": "An undetermined constraint turns the candidate down where the unknown can affect where the gap starts (the source relation of question 1); otherwise it is left out, as you ruled on question 2."; Part 1, 2026-12-08, point 1 in Leo's words: "a candidate is taken only if every constraint that counts is absent, undetermined, or satisfied under the trial".
- Basis: FOLLOWS (`x`, the verdicts). PROPOSED (`b.len`'s decision: specification 2.3's last paragraph, which marks its second half PROPOSED). G was in the sitting's table under "Decide from the rest" (20 mm); the rulings list only the `Bracket` and its two variants as shown.
- Needs: counts, gap-origins, measure, reference, solve-report, real-search

```ri
structure def Beam {
    param len : Length
    constraint len == 7mm
}
structure def Asm {
    param use_b : Bool
    let x : Length = auto
    constraint x == 20mm
    sub b : Beam where use_b {
        len = auto
    }
    constraint self.b.len == x / 2 where use_b
}
```

| Path | Expect |
|---|---|
| Asm.x | 20 mm (decided); with the searches, within the tolerance the search states |
| Asm/constraint[0] | satisfied |
| Asm.b | presence undetermined |
| Asm/constraint[1] | presence undetermined (treated as undetermined; left out) |
| Asm/auto[b.len] | PROPOSED: presence undetermined, cause `use_b`; in no part, no decision |

- Under the option not picked: withhold. `x` has no value; "without it `x` would be 20 mm" (sitting Q2 table).
- Candidates: yes. `Asm.x`: 14mm, 20mm. No list for `b.len`: it is in no part (specification 2.3, last paragraph).
- Existing entry: same, `unknowns/undetermined-presence-in-solve-left-open` (same source; pins the two presence rows; `x`, the first constraint's verdict and the summary held open for #10610; Last part A). Related: `unknowns/absent-sub-unknown-left-out-of-solve` (`use_b` false).
- Parse: exit 0. The summary count for an unknown with no decision is settled by building (sitting Part 1) and is not pinned.

## Part 1. Braces

### what-a-sub-is-given-is-read-before-its-first-trial

- Tests: everything a sub's solve is given, arguments and the writer's names that its braces constraints read, is read before its first trial, so a dependence on the sub's own answer is a cycle, and a dependence on the parent's unknown nests.
- From: sitting Q3 (`RigA`, `RigB`, `Rig`); design draft, table rows `RigA`/`RigB` and `Rig`; rulings, "By building the reference" (shown: "cycle for `RigA` and `RigB`"); specification 1, "Given" and "Cycle" (which names this entry).
- Rests on: Q3, 2026-12-08. Leo: "Reported Cycle." The option: "Everything a sub's solve is given, arguments and the writer's names alike, is read before its first trial. What depends on the solve's own answer is a cycle and is reported." Shown: "`RigA` a cycle (pinned), `RigB` a cycle, `Rig` 10 mm and 15 mm (pinned)".
- Basis: RULED.
- Needs: measure, reference, real-search

```ri
structure def Motor { param d : Length = auto   param floor : Length = 0mm   constraint d >= floor   constraint d <= 15mm }

structure def RigA { let half = self.m.d / 2   sub m : Motor { floor = self.half   constraint d == 10mm } }
structure def RigB { let half = self.m.d / 2   sub m : Motor { constraint d == 10mm   constraint d > self.half } }

structure def Shaft { param shaft_d : Length = auto   constraint shaft_d >= 4mm   constraint shaft_d <= 20mm }
structure def Rig   { let w : Length = auto   constraint w == 10mm   sub m : Shaft { constraint shaft_d == w + 5mm } }
```

| Path | Expect |
|---|---|
| RigA.m.d | failure cycle |
| RigA.half | failure cycle |
| RigA.m.floor | failure cycle |
| RigB.m.d | failure cycle |
| RigB.half | failure cycle |
| Rig.w | 10 mm (decided); with the searches, within the tolerance the search states |
| Rig.m.shaft_d | 15 mm (decided, by `m`'s solve under `Rig`'s trial); with the searches, within the tolerance the search states |
| Rig.m/braces/constraint[0] | satisfied |

- Under the option not picked: "under each trial": `RigA` cycle, `RigB` 10 mm with `half` 5 mm, `Rig` cycle (changes a pinned answer). "Split": `RigA` cycle, `RigB` 10 mm and 5 mm, `Rig` 10 mm and 15 mm (sitting Q3 table).
- Candidates: yes. `RigA.m.d`: 10mm and `RigB.m.d`: 5mm, 10mm (none is tried: the ring is met before the first trial). `Rig.w`: 5mm, 10mm; `Rig.m.shaft_d`: 10mm, 15mm.
- Existing entry: same, `braces/braces-constraint-reads-writer-scope` (`Motor`, `RigA`, `RigB` with this source; `RigA` pinned cycle, `RigB` open, given in Last part A; its own `Rig` is a different model with `bore`); `braces/braces-constraint-reads-parent-unknown` (this `Rig` with the shaft definition named `Motor`; pins 10 mm and 15 mm). Leaf α can pin `RigB` in the first and needs no new file for `Rig`.
- Parse: exit 0.

### instance-made-in-braces-belongs-to-writer

- Tests: an instance made by an expression written in a sub's braces, an argument's or a `let`'s, belongs to the writer, so its constraints do not count for the sub's own unknown; naming it first, in the writer or in the braces, changes nothing.
- From: sitting Part 1 smaller point 2 (three forms); addendum F2; specification 1, "Inside an instance".
- Rests on: F2, dialog of 2026-12-09: Leo picked "The writer's: 4 mm (Recommended)". The option: "An instance made by any expression written in braces, an argument's, a `let`'s or a constraint's, belongs to the writer, by where its text is." Shown: "the three forms of the `Motor` and `Flange` design all answer 4 mm with the flange violated". This replaces his "LGTM" on Part 1's point 2.
- Basis: RULED (values, flange verdicts). FOLLOWS (summaries).
- Today: "The compiler pass that records what constraints can read takes B's side today and changes under A" (addendum F2).
- Needs: counts, measure, reference, real-search

```ri
structure def Flange { param d : Length   constraint d >= 5mm }
structure def Motor {
    param shaft_d : Length = auto
    constraint shaft_d >= 4mm
    constraint shaft_d <= 4mm
    param mount : Flange
}
structure def Rig1 { sub m : Motor { mount = Flange(d: shaft_d) } }
structure def Rig2 { let f = Flange(d: self.m.shaft_d)   sub m : Motor { mount = f } }
structure def Rig3 { sub m : Motor { let f = Flange(d: shaft_d)   mount = f } }
```

| Path | Expect |
|---|---|
| Rig1.m.shaft_d | 4 mm (decided); with the searches, within the tolerance the search states |
| Rig1.m.mount/made[0]/constraint[0] | violated |
| Rig2.m.shaft_d | 4 mm (decided); with the searches, within the tolerance the search states |
| Rig2.f/made[0]/constraint[0] | violated |
| Rig3.m.shaft_d | 4 mm (decided); with the searches, within the tolerance the search states |
| Rig3.m/braces.f/made[0]/constraint[0] | violated (path form by the corpus's `/braces.name` convention; the leaf confirms) |
| Rig1/summary, Rig2/summary, Rig3/summary | violated 1, undetermined 0, failed 0 each |

- Under the option not picked: point 2 as approved (B): forms 1 and 2 the same; form 3 no value, "the flange's `d >= 5mm` counts for `shaft_d`, which must also be 4 mm" (addendum F2 table).
- Candidates: yes. `RigN.m.shaft_d`: 5mm, 4mm for each root. (5 mm meets the flange and breaks `shaft_d <= 4mm`.)
- Existing entry: same, `unknowns/argument-made-instance-does-not-bear-on-receivers-auto` (forms 1 and 2 as `RigA`/`RigB`; pinned). Form 3: none.
- Parse: exit 0.

### writer-flange-read-by-braces-constraint-is-cycle

- Tests: a flange named in the writer from the sub's own unknown, read by a constraint in the sub's braces, is a cycle, because the sub's solve reads it before its first trial.
- From: addendum F2 ("One thing that stays under both, from your question 3 ruling").
- Rests on: Q3, 2026-12-08: "Everything a sub's solve is given, arguments and the writer's names alike, is read before its first trial. What depends on the solve's own answer is a cycle and is reported." Not shown with F2.
- Basis: FOLLOWS.
- Needs: reference

```ri
structure def Flange { param d : Length   constraint d >= 5mm }
structure def Motor {
    param shaft_d : Length = auto
    constraint shaft_d >= 4mm
    constraint shaft_d <= 4mm
    param mount : Flange
}
structure def Rig { let f = Flange(d: self.m.shaft_d)   sub m : Motor { mount = f   constraint f.d >= 5mm } }
```

| Path | Expect |
|---|---|
| Rig.m.shaft_d | failure cycle |
| Rig.f | failure cycle |

- Under the option not picked: "under each trial" (Q3, not picked) would read `f` under each trial; the documents give no answer for this model under it.
- Candidates: yes. `Rig.m.shaft_d`: 4mm (none is tried).
- Existing entry: none.
- Parse: exit 0.

### braces-constructor-auto-stays-compile-error

- Tests: an `auto` written as a constructor's argument inside a `let` in a sub's braces is still a compile error, though the reason the instance plan gave for it is gone.
- From: addendum F2 ("Under A the made plate is the writer's, so that reason goes; whether the error stays is then a separate choice"); rulings F2 shown; the seven smaller points, point 7.
- Rests on: the seven smaller points, third dialog of 2026-12-12: Leo picked "All seven stand", with "(7) `sub p : Plate { let c = Plate(t: auto) }`, an `auto` in a constructor call inside a sub's braces, stays a compile error for now; your ruling that what braces make is the writer's removed its stated reason, and nothing uses it."
- Basis: RULED.
- Needs: none of the plan's words (the existing entry runs today under the instance plan's `compile-error`).

```ri
structure def Plate { param t : Length = 3mm }
structure def Asm {
    sub p : Plate {
        let c = Plate(t: auto)
    }
}
```

| Path | Expect |
|---|---|
| (file) | compile error, code `AutoInSubBraces` |

- Under the option not picked: none offered.
- Candidates: no: other reason (a compile error; nothing is solved).
- Existing entry: same, `braces/braces-constructor-argument-auto-rejected` (same source; pins the error and its message). Its `answer_basis` gives the reason "the `let` would be `Asm.p`'s, so it has no single owner", which F2 removed; leaf α rewrites that reason and keeps the pin.
- Parse: exit 0.

## Part 1. What a solve answers

### solve-that-finds-nothing-answers-a-value

- Tests: a solve that finds no value answers a value giving the unknown its reason, not a failure: what reads the unknown is undefined or undetermined, `determined` reads false, and a designer can write a fallback.
- From: addendum F3; rulings F3 shown; specification 2.3, "No value fits", and 2.7. The line `x_safe` is the F3 option's "a designer can write `let t_safe = if determined(t) then t else 5mm`", added here as a member nothing reads.
- Rests on: F3, dialog of 2026-12-09: Leo picked "A value (Recommended)". Shown: "the solve answers a value, `x` undefined carrying the reason, `y` undefined, the three constraints undetermined, `ok` false, summary 3 undetermined and 0 failed, `check` fails".
- Basis: RULED (`x_safe`: FOLLOWS).
- Needs: measure, reference, solve-report, real-search

```ri
structure def S {
    param x : Length = auto
    constraint x >= 5mm
    constraint x <= 3mm
    let y = x * 2
    constraint y <= 100mm
    let ok = determined(x)
    let x_safe = if determined(x) then x else 5mm
}
```

| Path | Expect |
|---|---|
| S.x | value undefined (no value fits: `x >= 5mm` and `x <= 3mm`) |
| S.y | value undefined |
| S/constraint[0], S/constraint[1], S/constraint[2] | undetermined |
| S.ok | false |
| S.x_safe | 5 mm |
| S/summary | violated 0, undetermined 3, failed 0 |
| S, `check` | fails |

- Under the option not picked: column 2 (the solve fails, the unknown reads it as undefined): the same rows, and the solve's own answer is a failure; column 3 (the failure spreads): `x`, `y`, the constraints and `ok` blocked, summary "failed", `check` fails (addendum F3 table).
- Candidates: yes. `S.x`: 2mm, 4mm, 6mm. All turned down; the contradiction is visible in the source.
- Existing entry: related, `braces/braces-conflict-unsatisfiable-or-violated` (`Rig.m1.shaft_d` value undefined, its readers undetermined, summary failed 0: the pinned entry F3 cites).
- Parse: exit 0.

### candidate-that-makes-the-gap-is-turned-down

- Tests: a constraint that is undetermined because of the candidate itself turns the candidate down.
- From: addendum F1 (the count model; the reciprocal model); design draft, table row 4; rulings, "By building the reference" (shown: "3").
- Rests on: F1, 2026-12-09, "Turned down (Recommended)": "An undetermined constraint turns the candidate down where the unknown can affect where the gap starts". Shown: "the count model, `n` = 3".
- Basis: RULED (`M`); FOLLOWS (`S`, the reciprocal, which was in the addendum's table and not in the option shown).
- Needs: counts, gap-origins, reference, discrete-search

```ri
structure def Vent { param area : Length = 2mm }
structure def M { param n : Int = auto   sub vents : List<Vent>
                  constraint n >= 1   constraint n <= 3
                  constraint vents[2].area >= 1mm   constraint vents.count == n }
structure def S { param n : Int = auto   constraint n >= 1   constraint n <= 3   constraint 6 / (n - 2) >= 3 }
```

| Path | Expect |
|---|---|
| M.n | 3 (decided) |
| M.vents[2].area | 2 mm |
| M/constraint[2] | satisfied |
| S.n | 3 (decided): at 1 the constraint is violated (−6), at 2 undetermined (division by zero, caused by the candidate) |
| S/constraint[2] | satisfied |

- Under the option not picked: F1 option B: `M.n` no value, "not unique" (1, 2 and 3 pass); `S.n` no value, not unique (2 and 3 pass) (addendum F1 table).
- Candidates: yes. `M.n`: 1, 2, 3. `S.n`: 1, 2, 3. An integer division by zero evaluates to undefined (`crates/reify-expr/src/lib.rs::div_by_zero_is_undef`).
- Existing entry: same, `trial-infeasibility/index-past-end-on-trial-rejects-candidate` (`M`, same source, pinned 3). `S`: none.
- Parse: exit 0.

### gap-cause-followed-through-let

- Tests: the cause of an undetermined verdict is followed back through a `let`, so a constraint written through a `let` and the same constraint written inline are judged alike.
- From: addendum F1, "Settled by building under A": "the cause is followed back through `let`s, so that `let y = xs[3].w + p   constraint y > 0` and `constraint xs[3].w + p > 0` are judged alike when only `p` is missing". The roots around those two lines are the models seat's.
- Rests on: F1, 2026-12-09, "Turned down (Recommended)" (quoted above); Q3, 2026-12-08, Leo's rule: "let b = bar; foo(b) is equivalent to foo(bar)". Specification 1, "Cause": "followed back through the cells the constraint read", and, PROPOSED there, "it is followed through any `let`".
- Basis: FOLLOWS.
- Needs: counts, gap-origins, reference, discrete-search

```ri
structure def Vent { param w : Length = 2mm }
structure def LetForm {
    param p : Length
    param n : Int = auto
    sub xs : List<Vent>
    constraint n >= 1
    constraint n <= 4
    constraint xs.count == n
    let y = xs[3].w + p
    constraint y > 0mm
}
structure def InlineForm {
    param p : Length
    param n : Int = auto
    sub xs : List<Vent>
    constraint n >= 1
    constraint n <= 4
    constraint xs.count == n
    constraint xs[3].w + p > 0mm
}
structure def BracketLet {
    param load : Force
    param t : Length = auto
    constraint t == 5mm
    let stress = load / (t * 20mm)
    constraint stress <= 200MPa
}
structure def BracketInline {
    param load : Force
    param t : Length = auto
    constraint t == 5mm
    constraint load / (t * 20mm) <= 200MPa
}
```

| Path | Expect |
|---|---|
| BracketLet.t | 5 mm (decided): the stress constraint's own cause is the cell `stress`, which `t` can affect; followed through the `let`, the gap starts at `load`, which it cannot, so the constraint is left out |
| BracketLet/constraint[1] | undetermined (cause `load`) |
| BracketInline.t | 5 mm (decided), as `BracketLet` |
| BracketInline/constraint[1] | undetermined (cause `load`) |
| LetForm.n | 4 (decided): at 1 to 3 `xs[3]` is past the end, a cause `n` affects, so turned down; at 4 the only cause is `p`, so the constraint is left out |
| LetForm/constraint[2] | undetermined (cause `p`) |
| InlineForm.n | 4 (decided), as `LetForm` |
| InlineForm/constraint[2] | undetermined (cause `p`) |

- Under the other reading: a cause that stops at `y` (which `n` can affect) would turn 4 down as well: `LetForm.n` no value fits while `InlineForm.n` is 4. In the same way a cause that stops at `stress` would turn 5 mm down: `BracketLet.t` no value fits while `BracketInline.t` is 5 mm, where the ruling of 2026-12-08 ("Decide from the rest") was shown at 5 mm for the inline form. The plan's 5.3 (leaf γ₂) and the second critic's finding on the walk.
- Candidates: yes. `LetForm.n`, `InlineForm.n`: 1, 2, 3, 4 each. `BracketLet.t`, `BracketInline.t`: 4mm, 5mm each.
- Existing entry: related, `trial-infeasibility/index-past-end-on-trial-rejects-candidate`.
- Parse: exit 0.

### inner-part-broken-whatever-given-takes-outer-value

- Tests: an inner instance whose own solve finds nothing at any argument turns down every outer candidate, because the outer unknown can affect the inner solve, and the report carries the inner reason.
- From: addendum F1 (the `Inner` model); specification 2.1 (which names this entry) and Part 5 point 5.
- Rests on: F1, 2026-12-09, "Turned down (Recommended)". Shown: "`Inner` broken whatever it is given, `x` has no value and the report carries `Inner`'s reason". The option called it "Coarse in one case".
- Basis: RULED. The rulings list it under "Open with Leo", item 1 ("the coarse case of an inner part broken whatever it is given"); specification Part 5 point 5: "A finer definition would follow the inner failure to its own cause."
- Needs: counts, gap-origins, measure, reference, solve-report, real-search

```ri
structure def Inner { param a : Length   param k : Length = auto   constraint k >= 5mm   constraint k <= 3mm   constraint k <= a }
structure def Outer { let x : Length = auto   constraint x >= 1mm   constraint x <= 9mm   sub i : Inner { a = x } }
```

| Path | Expect |
|---|---|
| Outer.x | value undefined (no value fits); the report carries `Inner`'s reason (`k >= 5mm` and `k <= 3mm`) |
| Outer.i.k | value undefined (no value fits) |

- Under the option not picked: F1 option B: `x` = 5 mm, with `Inner`'s verdicts undetermined (addendum F1 table).
- Candidates: yes. `Outer.x`: 2mm, 5mm, 8mm; `Outer.i.k`: 2mm, 4mm, 6mm. Every inner and outer candidate is turned down; the inner contradiction is visible in the source.
- Existing entry: none.
- Parse: exit 0.

## Part 2. Objectives, and which candidate is better

### use-site-objective-through-a-let

- Tests: a part's objective applies to its unknown when the `auto` is moved to the use site and the owner writes no objective, whether the unknown is written `auto` in place or named by a `let` first.
- From: sitting Q5 first model (`AsmA`); specification 2.2, "Second", case 2 (which names this entry); the plan's decision D11 item 5. `AsmB` is the plan session's: `AsmA` with the unknown named by a `let`. This entry was `part-objective-follows-unknown-moved-to-use-site` in the first catalogue seat's version; it takes the name the specification gives it.
- Rests on: `AsmA`: Q5, dialog of 2026-12-09: Leo picked "Yes: 5 mm (Recommended)". The option: "A part's objective follows an unknown moved to the use site, as its constraints do." Shown: "`Plate` with `t` from 3 mm to 9 mm and `minimize t`, used as `sub p : Plate { t = auto }` under `constraint self.p.t >= 5mm`: `t` = 5 mm". The objectives follow-up of 2026-12-09 builds this case meanwhile. `AsmB`: PROPOSED, specification 2.2, "Second", case 2: "PROPOSED, by the rule that a `let` is transparent: the unknown may be written `auto` in place (`sub p : Plate { t = auto }`) or named first (`let u : Length = auto` and `t = u`), with the same answer". Leo's rule of 2026-12-08: "let b = bar; foo(b) is equivalent to foo(bar)".
- Basis: RULED (`AsmA`). PROPOSED (`AsmB`).
- Needs: measure, reference, objective, real-search

```ri
structure def Plate { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def AsmA  { sub p : Plate { t = auto }   constraint self.p.t >= 5mm }
structure def AsmB  { let u : Length = auto   sub p : Plate { t = u }   constraint self.p.t >= 5mm }
```

| Path | Expect |
|---|---|
| AsmA.p.t | 5 mm (decided); with the searches, within the tolerance the search states |
| AsmA/constraint[0] | satisfied |
| AsmB.u | PROPOSED: 5 mm (decided); with the searches, within the tolerance the search states |
| AsmB.p.t | PROPOSED: 5 mm, as `AsmB.u` |
| AsmB/constraint[0] | satisfied |

- Under the option not picked: no: 7 mm, the middle of 5 to 9 (sitting Q5). For `AsmB`, the first draft of the specification read case 2 as the `auto` written in place only, under which `Plate`'s objective, reading an unknown it cannot choose, was refused (the first critic round of 2026-12-13 found it).
- Candidates: no: real-valued (`minimize t` at the bound). Illustrative: `AsmA/auto[p.t]` and `AsmB.u`: 3mm (breaks `>= 5mm`), 5mm, 7mm, 9mm.
- Existing entry: related, `unknowns/definition-objective-on-use-site-auto-open` (constructor form, strict bound, no upper bound; pins only compilation; Last part A).
- Parse: exit 0.

### child-objective-on-own-unknown-does-not-steer-parent

- Tests: a child's objective about the child's own unknown is used once, by the child, and does not also steer the parent's unknown given to it.
- From: sitting Q5, the paragraph on what must hold under "yes" whatever the exact rule; specification 2.2, "Second", case 2. The sitting gives `len` "between 10 mm and 100 mm" without saying where; this source writes those bounds in `Asm`.
- Rests on: Q5, 2026-12-09, "Yes: 5 mm (Recommended)": "It must hold that a child's objective about the child's OWN unknown is used once, by the child, and does not also steer the parent (second model in the preview)." Shown: "`k` = 0 whatever `len`, and `len` = 55 mm".
- Basis: RULED. Note: `Beam`'s `k >= 0mm` counts for `len` (through `a`'s solve) and has slack 0 at every `len`, so "the largest smallest slack" alone ties every `len` from 10 mm to 100 mm; 55 mm comes from specification 2.2, "Third"'s PROPOSED "then the next smallest". The middle is the objectives design's (#11678).
- Needs: measure, reference, objective, real-search, default-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k >= 0mm   constraint k <= len   minimize k }
structure def Asm  { sub a : Beam { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| Asm.a.k | 0 mm (decided, by `a`'s own solve, at every `len`); with the searches, within the tolerance the search states |
| Asm.a.len | 55 mm (decided); with the searches, within the tolerance the search states |

- Under the option not picked: not stated for this model.
- Candidates: no: real-valued. Illustrative: `Asm/auto[a.len]`: 10mm, 55mm, 100mm; `Asm.a.k`: 0mm, 5mm.
- Existing entry: none.
- Parse: exit 0.

### objectives-from-two-places-on-one-solve-refused

- Tests: a solve handed objectives from two places (the owner's own, and a part's objective following an unknown moved to the use site) is refused, with the failure "not built yet" naming them, until the objectives design rules.
- From: sitting Q6 (the model with `maximize y`); specification 2.2, "Second" (its paragraph on what is refused) and 2.7; the plan's 5.7 and decision D5.
- Rests on: the objectives follow-up, dialog of 2026-12-09: Leo picked "Its own design, soon (Recommended)". The option: "Refused with an error naming the objectives: objectives from two places on one solve; an objective that reads an unknown it cannot choose." The built case is a part's objective following a moved unknown "where the owner wrote none"; here `Asm` wrote `maximize y`. The form of the refusal: specification 2.2, "A refusal is a kind of problem not built yet (2.7): the failure names the objectives and task #11678, and nothing falls back to the default"; the plan's D5 (recommended there, Leo's to approve).
- Basis: FOLLOWS (the refusal). PROPOSED (its form, the failure "not built yet": the plan's D5).
- Needs: objective

```ri
structure def Beam { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def Asm  { sub a : Beam { len = auto }   let y : Length = auto
                     constraint y >= 0mm   constraint y <= self.a.len   maximize y }
```

| Path | Expect |
|---|---|
| Asm's solve of `a.len` and `y` | failure "not built yet", naming `maximize y`, `Beam`'s `minimize len` and task #11678; the rest of the design is worked out (the plan's scenario H2) |
| Asm.a.len, Asm.y | not stated beyond the failure, which covers every part of the solve's group (specification 2.7, PROPOSED) |

- Note: specification 2.2 says that "exactly one of three cases gives a part its terms", and case 2 applies only "where no such term can be affected by the part" (a term of the objectives written in the owner's own definition). Read alone, that makes this part case 1 (`maximize y`) and hands it no second objective. The ruling's words "where the owner wrote none" make this the case of objectives from two places, which is the answer pinned here.
- Under the options not picked (question 6, unruled, sent to #11678): the nearest alone: `y` = `len` = 100 mm; in order, the middle last: 100 mm and 100 mm; the deepest first: 10 mm and 10 mm; adding them: not unique (sitting Q6).
- Candidates: no: other reason (the answer is a refusal before any trial).
- Existing entry: none.
- Parse: exit 0.

### use-site-objective-leaves-other-unknown-tied

- Tests: where the one objective a part uses chooses one of its unknowns and leaves another, tied to it by a constraint, with several equally good values, the first is decided and the second is not unique.
- From: sitting Q6 "Model 6" (the same without `maximize y`).
- Rests on: for `a.len`: "Several equally good candidates, where one unknown has the same value in all of them", dialog of 2026-12-13: Leo picked "Yes: wall is 2 mm". The option: "Judged unknown by unknown: an unknown with the same value in every equally good candidate is decided, and the others are not unique, with two candidates shown." With Q5, 2026-12-09, "Yes: 5 mm (Recommended)": "A part's objective follows an unknown moved to the use site, as its constraints do." For `y`: PROPOSED. Whether the default settles a tie a written objective leaves is the objectives design's (task #11678); specification 2.2, "Third": "until it rules, it does not".
- Basis: FOLLOWS (`a.len`); PROPOSED (`y`).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def Beam { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def Asm  { sub a : Beam { len = auto }   let y : Length = auto
                     constraint y >= 0mm   constraint y <= self.a.len }
```

| Path | Expect |
|---|---|
| Asm.a.len | 10 mm (decided): it is 10 mm in every best candidate (`Beam`'s `minimize len` follows the unknown; `Asm` writes no objective); with the searches, within the tolerance the search states |
| Asm.y | PROPOSED: no value, not unique; two best candidates that differ in `y` shown (every `y` from 0 mm to 10 mm is equally good under `minimize len`). Owner of whether the default settles it: #11678 |

- Under the options not picked: today's "No: wall has no value" (unknowns chosen together are answered together): `a.len` no value too, the part not unique. Question 6's options (unruled): "the nearest alone", `a.len` 10 mm, `y` not unique; "in order, the middle last", `a.len` 10 mm, `y` 5 mm (sitting Q6).
- Candidates: no: real-valued. Illustrative: `Asm/auto[a.len]`: 10mm, 20mm; `Asm.y`: 0mm, 5mm, 10mm (the best are (10 mm, 0 mm), (10 mm, 5 mm), (10 mm, 10 mm)).
- Existing entry: none.
- Parse: exit 0.

### container-objective-cannot-choose-child-own-unknown

- Tests: a container's objective that reads an unknown a child's own definition writes is refused until the objectives design rules, with the failure at the container's planning node; written at the use site, the same unknown is the container's and its objective chooses it, at any depth.
- From: sitting Q4 (`Rivet`, `Panel`); addendum O (`Leaf`, `Mid`, `Top`, and the route through `Mid`); design draft, table last row. `PanelAtUse` is sitting Q4's "write `sub r : Rivet { n = auto }`"; `MidPass`/`TopPass` are addendum O's second `Mid`/`Top`, renamed to share one file.
- Rests on: the objectives follow-up, 2026-12-09, "Its own design, soon (Recommended)": "Refused with an error naming the objectives: objectives from two places on one solve; an objective that reads an unknown it cannot choose." Built meanwhile: "an objective over unknowns written in its own definition". Question 4 itself: "Not ruled" (rulings Part 2). Where the failure sits: the plan's 5.4 ("The summary reads the planning node of an instance that writes an unknown or an objective, so that a refused objective on an instance with no unknown of its own is counted and not silent") and D5.
- Basis: FOLLOWS (the refusals; `PanelAtUse` and `TopPass`). PROPOSED (the failure's form and place: the plan's D5 and 5.4; `Panel.r.n` and `Top.m.leaf.t`: whether the child's own solve still runs beside the refusal is not stated; owner #11678).
- Needs: groups, measure, reference, objective, real-search

```ri
structure def Rivet { param n : Real = auto   constraint n >= 10   constraint n <= 100   pub let cost = 0.5 * n }
structure def Panel { sub r : Rivet   minimize self.r.cost }
structure def PanelAtUse { sub r : Rivet { n = auto }   minimize self.r.cost }

structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid  { sub leaf : Leaf }
structure def Top  { sub m : Mid   minimize self.m.leaf.mass }
structure def MidPass { param leaf_t : Length = auto   sub leaf : Leaf { t = leaf_t } }
structure def TopPass { sub m : MidPass { leaf_t = auto }   minimize self.m.leaf.mass }
```

| Path | Expect |
|---|---|
| Panel/solves | failure "not built yet", naming `minimize self.r.cost` and task #11678 (`Panel` has no unknown of its own, so the failure is at its planning node) |
| Panel/summary | counts that failure |
| Panel.r.n | open (#11678). By the letter of the specification `Rivet`'s own solve is not `Panel`'s, and would decide `n` by the default (55); whether it runs beside the refusal is not stated |
| PanelAtUse.r.n | 10 (decided); with the searches, within the tolerance the search states |
| Top/solves | failure "not built yet", naming `minimize self.m.leaf.mass` and task #11678 |
| Top/summary | counts that failure |
| Top.m.leaf.t | open (#11678), as `Panel.r.n` |
| TopPass.m.leaf.t | 3 mm (decided); with the searches, within the tolerance the search states |

- Under the options not picked (question 4, unruled): no (A): `n` = 55 decided inside `r`, `Panel`'s objective chooses nothing and is reported; `PanelAtUse` 10. By inheritance (B) or by reading (C): `n` = 10 (sitting Q4). Grandchild: under "no", `t` = 6 mm, `TopPass` 3 mm; by inheritance, 3 mm (only because neither `Leaf` nor `Mid` writes an objective); by reading, 3 mm at any depth (addendum O).
- Candidates: partly. The refusals: no: other reason. `PanelAtUse` and `TopPass`: no: real-valued (`minimize` at a bound). Illustrative: `PanelAtUse/auto[r.n]`: 10, 55, 100; `TopPass/auto[m.leaf_t]`: 3mm, 6mm, 9mm.
- Existing entry: none (`guards-and-presence/guard-reads-own-solved-unknown` has an unrelated `Panel`).
- Parse: exit 0.

### container-objective-does-not-reach-child-unknown

- Tests: a container's objective that reads no unknown of a child's own definition is not refused and does not reach the child: the child decides its own unknown by its own terms or the default, and its decision carries a note naming the container's objective.
- From: the plan's decision D8 (its model) and 5.7 (the row "A container's objective, above a child with its own unknown and no objective"); specification 2.2, "Second", the statement on a container's objective (which names this entry).
- Rests on: third dialog of 2026-12-13: Leo picked "The default, with a note (Recommended)", until the objectives design rules. The option: "The child decides `k` by the default, the middle: 5 mm. Its decision carries a note that names the container's objective and says it was not applied, with task #11678. The written objective is then neither used nor silent." Shown on this model. Specification 2.2: "A container's objective does not reach an unknown that a child's definition writes. Where no term of it reads that unknown, nothing is refused: the child's part is compared by its own terms or by the default, and its decision carries a note that names the container's objective and task #11678. The language specification's 10.5 says such a child inherits the container's objective; whether it does is the objectives design's". `w` itself is case 1 (2026-12-09, "Its own design, soon (Recommended)": built meanwhile, "an objective over unknowns written in its own definition").
- Basis: RULED (`w` 1 mm; `c.k` 5 mm and its note).
- Needs: measure, reference, objective, solve-report, real-search, default-search

```ri
structure def C { param k : Length = auto(free)   constraint k >= 2mm   constraint k <= 8mm }
structure def P { param w : Length = auto   constraint w >= 1mm   constraint w <= 9mm   minimize w   sub c : C {} }
```

| Path | Expect |
|---|---|
| P.w | 1 mm (decided; the case that gave its terms: its own definition's objective); with the searches, within the tolerance the search states |
| P.c.k | 5 mm (decided; the case that gave its terms: the default; the decision carries a note naming `P`'s `minimize w` and task #11678); with the searches, within the tolerance the search states |
| P/solves, P.c/solves | no failure |

- Under the option not picked ("The default, no note"): the same values with no note. Not offered: refusing the child's solve, which would change the 60 mm and 40 mm of `owner-constraint-on-child-decision-counts`. Under the language specification's 10.5 (inheritance), `k` would be minimised to 2 mm.
- Candidates: no: real-valued. Illustrative: `P.w`: 1mm, 5mm, 9mm; `P.c.k`: 2mm, 5mm, 8mm (the listed middle is 5 mm; `auto(free)` takes one of several best only where they tie, and here there is one).
- Existing entry: none. Related tracked sources that change under this row, with the note: `examples/objective_inheritance.ri`, `crates/reify-cli/tests/fixtures/explain_inherited.ri`, `tests/prd-gate/fixtures/objective_inherit_ambiguous.ri` (the plan's 5.7).
- Parse: exit 0. Compile not checked: `sub c : C {}`, with empty braces, parses.

### plain-auto-with-equal-best-values-not-unique

- Tests: a plain `auto` with several equally good values has no value, and two of them are shown.
- From: sitting Q7; design draft, table row "`n : Int = auto` from 1 to 4"; rulings, "By building the reference" (shown: "not unique for an integer from 1 to 4"); specification 2.3, "Not unique".
- Rests on: Q7, dialog of 2026-12-09: Leo picked "Fail (Recommended, held loosely)". The option: "A plain `auto` with two equally good values has no value, and the report shows two of them." Shown: "`minimize (x - 2) * (x - 2) * (x - 8) * (x - 8)` over 0 to 10, no value, 2 and 8 shown; `n : Int = auto` from 1 to 4, no value".
- Basis: RULED. `S`'s answer holds whichever way question 6 goes: the middle over 0 to 10 gives 2 and 8 the same slack (sitting Q7: "the `x` model ties only because it is symmetric"). Each root has one unknown, so the ruling on judging unknown by unknown does not change it.
- Needs: measure, reference, objective, solve-report, discrete-search, real-search, default-search

```ri
structure def S { param x : Real = auto   constraint x >= 0   constraint x <= 10
                  minimize (x - 2) * (x - 2) * (x - 8) * (x - 8) }
structure def N { param n : Int = auto   constraint n >= 1   constraint n <= 4 }
```

| Path | Expect |
|---|---|
| S.x | no value: not unique; 2 and 8 shown (with the searches, each within the tolerance the search states) |
| N.n | no value: not unique; two of 1, 2, 3, 4 shown |

- Under the option not picked: tie-break (say, the smallest): `x` = 2, `n` = 1 (sitting Q7).
- Candidates: yes. `S.x`: 2, 5, 8 (2 and 8 both give 0, the least a product of squares can be, visible in the source; 5 gives 81). `N.n`: 1, 2, 3, 4.
- Existing entry: none.
- Parse: exit 0.

### not-unique-is-judged-unknown-by-unknown

- Tests: among several equally good candidates of one part, an unknown with the same value in all of them is decided and an unknown whose value differs is not unique; a constraint that ties the two and that every best candidate satisfies does not take the decided unknown's value away.
- From: rulings, 2026-12-13, "Several equally good candidates, where one unknown has the same value in all of them" (the model `Lid`); specification 2.3, "Not unique" (which names this entry). `LidUntied`, the same without the last constraint, is the plan session's control.
- Rests on: the dialog of 2026-12-13: Leo picked "Yes: wall is 2 mm". The option: "Judged unknown by unknown: an unknown with the same value in every equally good candidate is decided, and the others are not unique, with two candidates shown. More of the design is worked out, and in the model writing the last constraint, which both candidates satisfy, does not take `wall`'s value away." Shown on `Lid`: "two candidates fit, (2, 2 mm) and (3, 2 mm), and an integer has no default; `clips` no value, not unique, 2 and 3 shown; `wall` 2 mm; "What reads wall is worked out. What reads clips is undetermined.""
- Basis: RULED (`Lid`). FOLLOWS (`LidUntied`: with no link between them, `clips` and `wall` are two parts, specification 1, "Link" and "Part", and the answers are the same under either option).
- Needs: counts, measure, reference, solve-report, discrete-search, real-search, mixed-search

```ri
structure def Lid {
    param clips : Int = auto
    param wall : Length = auto
    constraint clips >= 2
    constraint clips <= 3
    constraint wall == 2mm
    constraint clips * wall <= 10mm
}
structure def LidUntied {
    param clips : Int = auto
    param wall : Length = auto
    constraint clips >= 2
    constraint clips <= 3
    constraint wall == 2mm
}
```

| Path | Expect |
|---|---|
| Lid.clips | no value: not unique; 2 and 3 shown |
| Lid.wall | 2 mm (decided); with the searches, within the tolerance the search states |
| Lid/constraint[0], Lid/constraint[1] | undetermined (they read `clips`) |
| Lid/constraint[2] | satisfied |
| Lid/constraint[3] | undetermined (it reads `clips`) |
| LidUntied.clips | no value: not unique; 2 and 3 shown |
| LidUntied.wall | 2 mm (decided); with the searches, within the tolerance the search states |
| LidUntied/constraint[0], LidUntied/constraint[1] | undetermined |
| LidUntied/constraint[2] | satisfied |

- Under the option not picked: "No: wall has no value" ("unknowns chosen together are answered together"): `Lid.wall` no value, the part not unique; `LidUntied` the same as picked (two parts).
- Candidates: yes. `Lid.clips`, `LidUntied.clips`: 1, 2, 3, 4 (exhaustive over a range wider than the bounds); `Lid.wall`, `LidUntied.wall`: 1mm, 2mm, 3mm (2 mm is the only value meeting `wall == 2mm` exactly; with it both 2 and 3 meet `clips * wall <= 10mm`).
- Existing entry: none.
- Parse: exit 0.

### free-auto-takes-one-and-says-so

- Tests: an `auto(free)` with several equally good values is decided, takes one of them, and carries a warning that says so.
- From: sitting Q7 (the option's second sentence); specification 2.3, "`auto(free)`". The source is the plan session's: `N` of `plain-auto-with-equal-best-values-not-unique` with `auto(free)`.
- Rests on: Q7, dialog of 2026-12-09: Leo picked "Fail (Recommended, held loosely)". The option: "A plain `auto` with two equally good values has no value, and the report shows two of them. `auto(free)` takes one and says so." Which value it takes is PROPOSED: specification 2.3 ("every such unknown of a part takes its value from the same best candidate, and which one is fixed by the problem alone") and Part 5 point 10; what else `auto(free)` means is the objectives design's (#11678).
- Basis: FOLLOWS (decided, within 1 to 4, with the warning). PROPOSED (which value; not pinned).
- Needs: reference, objective, solve-report, discrete-search

```ri
structure def Pins { param n : Int = auto(free)   constraint n >= 1   constraint n <= 4 }
```

| Path | Expect |
|---|---|
| Pins.n | decided; its value is one of 1, 2, 3, 4 (which one is not pinned); the decision carries a warning that the value was taken from several equally good values |
| Pins/constraint[0], Pins/constraint[1] | satisfied |

- Under the option not picked: the tie-break of sitting Q7 (say, the smallest) would make plain and free alike: `n` = 1.
- Candidates: yes. `Pins.n`: 1, 2, 3, 4.
- Existing entry: none.
- Parse: exit 0. The expectation "one of" a set of values is a form the runner does not have; leaf α adds it with the forms of the plan's 5.11.

### objective-term-links-only-what-it-reads

- Tests: a term of an objective that is a sum ties only the unknowns that can affect it, so an unknown with no value that fits does not take the other's value away; naming the sum with a `let`, or writing two `minimize` lines, gives the same; an objective that is not a sum ties every unknown it reads.
- From: sitting Part 3 smaller point 1 (Leo's question, 2026-12-10: "wouldn't it be more uniform to say that minimize x plus y with no feasible value for x just minimizes y?"); rulings, 2026-12-13, "An objective that is a sum, where one of its unknowns has no value that fits" (the model `Frame` and its three variants); specification 2.6 and 2.2, "Second".
- Rests on: the dialog of 2026-12-13: Leo picked "Yes: post is 2 mm (Recommended)". The option: "A sum is taken term by term: a term ties together only the unknowns that can affect it. `rail` has no value, with its two constraints named; `post` is minimised on its own. Naming the sum with a `let` first gives the same, and so do two `minimize` lines, which the language specification adds together. An objective that is not a sum cannot be divided; it goes to the objectives design (task #11678), and until that rules both unknowns have no value there." Shown on `Frame`: "`rail` no value, nothing fits, `rail >= 5mm` and `rail <= 3mm` named; `post` 2 mm. The same answers for `let total = rail + post   minimize total` and for the two lines `minimize rail`, `minimize post`. For `minimize rail * post`: "rail, post: no value, until the objectives design rules"".
- Basis: RULED (values and what is named, all four roots). FOLLOWS (the verdicts, from F3, 2026-12-09).
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def Frame {
    param rail : Length = auto
    param post : Length = auto
    constraint rail >= 5mm
    constraint rail <= 3mm
    constraint post >= 2mm
    constraint post <= 10mm
    minimize rail + post
}
structure def FrameLet {
    param rail : Length = auto
    param post : Length = auto
    constraint rail >= 5mm
    constraint rail <= 3mm
    constraint post >= 2mm
    constraint post <= 10mm
    let total = rail + post
    minimize total
}
structure def FrameTwo {
    param rail : Length = auto
    param post : Length = auto
    constraint rail >= 5mm
    constraint rail <= 3mm
    constraint post >= 2mm
    constraint post <= 10mm
    minimize rail
    minimize post
}
structure def FrameProd {
    param rail : Length = auto
    param post : Length = auto
    constraint rail >= 5mm
    constraint rail <= 3mm
    constraint post >= 2mm
    constraint post <= 10mm
    minimize rail * post
}
```

| Path | Expect |
|---|---|
| Frame.rail | value undefined (no value fits: `rail >= 5mm` and `rail <= 3mm` named) |
| Frame.post | 2 mm (decided); with the searches, within the tolerance the search states |
| Frame/constraint[0], Frame/constraint[1] | undetermined |
| Frame/constraint[2], Frame/constraint[3] | satisfied |
| FrameLet.rail, FrameTwo.rail | value undefined (no value fits: `rail >= 5mm` and `rail <= 3mm` named) |
| FrameLet.post, FrameTwo.post | 2 mm (decided); with the searches, within the tolerance the search states |
| FrameProd.rail | value undefined (no value fits), until the objectives design (#11678) rules |
| FrameProd.post | value undefined (no value fits: one part with `rail`), until #11678 rules |
| FrameProd/constraint[0], [1], [2], [3] | undetermined |

- Under the options not picked: "No: post has no value" ("an objective ties every unknown it reads into one problem"): `post` no value in all four roots; "The middle: post is 6 mm" ("an objective that cannot be evaluated is left out, and the default applies").
- Candidates: partly. `FrameProd`: yes, `rail`: 2mm, 4mm, 6mm; `post`: 2mm, 6mm, 10mm (every candidate is turned down by `rail`'s contradiction, visible in the source). `Frame`, `FrameLet`, `FrameTwo`: `rail` yes on the same list; `post` no: real-valued (`minimize` at a bound), illustrative 2mm, 6mm, 10mm.
- Existing entry: none. This entry replaces the models seat's `SumObj` and `ProdObj`, which had the same shape with other names and were not shown to Leo.
- Parse: exit 0.

### objective-leaves-a-part-untouched

- Tests: in a definition whose objective no term of which one part's unknowns can affect, that part is compared by the default, while the part the objective reaches is compared by it.
- From: specification 2.2, "Second", case 3 (which names this entry). The source is the plan session's.
- Rests on: PROPOSED. Specification 2.2, case 3: "PROPOSED: a part that no term of a written objective can be affected by is in this case, though its owner writes an objective for another part". `t`'s answer is case 1 (2026-12-09, "Its own design, soon (Recommended)"), and the split into two parts follows from 2026-12-13, "Yes: post is 2 mm (Recommended)" ("a term ties together only the unknowns that can affect it").
- Basis: FOLLOWS (`t`). PROPOSED (`w`).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def S {
    let t : Length = auto
    let w : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    constraint w >= 1mm
    constraint w <= 5mm
    minimize t
}
```

| Path | Expect |
|---|---|
| S.t | 3 mm (decided; the case that gave its terms: its own definition's objective); with the searches, within the tolerance the search states |
| S.w | PROPOSED: 3 mm (decided; the case that gave its terms: the default); with the searches, within the tolerance the search states |

- Under the other reading (the owner's objective is the part's whatever it reads): `w` would be compared by `minimize t`, which every `w` from 1 mm to 5 mm leaves equal, and `w` would be not unique (specification 2.2, "Third": the default does not settle a tie a written objective leaves).
- Candidates: no: real-valued. Illustrative: `S.t`: 3mm, 7.5mm, 12mm; `S.w`: 1mm, 3mm, 5mm.
- Existing entry: none.
- Parse: exit 0.

### written-objective-on-a-bounded-unknown

- Tests: a written objective on a real unknown bounded on both sides decides the bound it presses on, with the reference on a listed set and with the search through trials alike.
- From: rulings, second dialog of 2026-12-13, "Which solver for real numbers is built first" (the model `Rib`); the plan's 5.6 and D3.
- Rests on: the dialog of 2026-12-13: Leo picked "Through trials first (Recommended)". The option: "One new search for real numbers, used for every part: it asks for points and the engine evaluates each by a trial." Shown on `Rib`: "the reference on the list 8, 14, 20 mm, 8 mm; the new search with every point a trial, 8 mm; the same search with its own arithmetic and one accepting trial, 8 mm, checked against the step before."
- Basis: RULED.
- Today: the old engine answers 14 mm, the centre (task #10497; the plan's 5.6: its penalty method lands outside the bound it presses against and falls back to its starting point).
- Needs: measure, reference, objective, real-search

```ri
structure def Rib { param th : Length = auto   constraint th >= 8mm   constraint th <= 20mm   minimize th }
```

| Path | Expect |
|---|---|
| Rib.th | 8 mm (decided); with the searches, within the tolerance the search states |
| Rib/constraint[0], Rib/constraint[1] | satisfied |

- Under the option not picked: "Existing solvers first, as picked": the existing numeric solver hosted, which answers 14 mm today (task #10497).
- Candidates: no: real-valued (`minimize` at a closed bound). Illustrative, the list Leo was shown: `Rib.th`: 8mm, 14mm, 20mm.
- Existing entry: none.
- Parse: exit 0.

### objective-on-a-strict-bound-decided-just-inside

- Tests: an objective that presses on a strict bound decides a value that fits and lies within the tolerance the search states for its values, with a note that the bound is strict.
- From: rulings, second dialog of 2026-12-13, "An objective that presses on a strict bound" (the models `Rig` and `Bar`); specification 2.3, "Just inside a strict bound"; the plan's 5.7 (its last paragraph) and 5.12 (the row "The same, where an objective presses on a strict bound"). This entry was `best-not-attained-is-not-built-yet` in the first catalogue seat's version, which answered "not built yet"; its root `OneSided` (an unknown bounded on one side, no objective) is dropped, as `objective-to-an-unbounded-side-finds-none-naming-the-range` says.
- Rests on: the dialog of 2026-12-13: Leo picked "Just inside the bound (Recommended)". The option: "Decided: a value that fits and lies within the tolerance the solve states for its values (for a length, at most the micrometre within which `==` holds). The decision carries a note that the bound is strict, so the value is as near as the tolerance and not a best. Close to what the old engine does. The same with a `let` naming the bound, and for `maximize` under `<`. An integer under `>` has a best and is not affected." Shown on `Rig`: "decided: above 1 mm and at most 1.001 mm; `gap > 1mm` satisfied; note: the bound is strict; the value is within the solve's tolerance of it". And on `Bar`: "decided: above 0 and at most 1 um (the old engine answers 1 um)".
- Basis: RULED (the values, `Rig/constraint[0]`, the note). FOLLOWS (`Rig/constraint[1]`, `Bar/constraint[0]`, which fit by the decided value).
- Today: the old engine answers 1 µm on `Bar` (as shown).
- Needs: measure, objective, solve-report, real-search

```ri
structure def Rig { param gap : Length = auto   constraint gap > 1mm   constraint gap < 50mm   minimize gap }
structure def Bar { param w : Length = auto   constraint w > 0mm   minimize w }
```

| Path | Expect |
|---|---|
| Rig.gap | decided: above 1 mm and at most 1.001 mm; the decision carries a note that the bound is strict and the value is within the search's tolerance of it |
| Rig/constraint[0] | satisfied |
| Rig/constraint[1] | satisfied |
| Bar.w | decided: above 0 mm and at most 1 µm (0.001 mm); the decision carries the same note |
| Bar/constraint[0] | satisfied |

- Under the options not picked: "No value, with the reason"; "Not built yet, as drafted" (this entry's answer in the first catalogue seat's version: the failure "not built yet", naming #11678).
- Candidates: no: real-valued. None listed: no best exists over the reals, and a listed run decides the least listed value that fits and gives no note (the note is the real search's, leaf λ; the plan's 13), which is the listed problem's answer. The entry runs with the searches only.
- Existing entry: none. Related: `unknowns/definition-objective-on-use-site-auto-open` (a strict bound under a use-site objective; Last part A gives its answer by this ruling).
- Parse: exit 0.

### objective-to-an-unbounded-side-finds-none-naming-the-range

- Tests: an objective that improves all the way to a side no constraint bounds gives its unknown no value, "none found", naming the range setting and the missing bound; with the bound written, the objective decides it.
- From: rulings, second dialog of 2026-12-13, "An objective that runs to a side no constraint bounds" (the model `AutoMinimize`, with the variant shown); specification 2.3, "No bound on that side"; the plan's 5.10 (the row "the range of a real unknown on a side no constraint bounds") and 5.12.
- Rests on: the dialog of 2026-12-13: Leo picked "No value, naming the setting (Recommended)". The option: "`thickness` has no value: the search ran to the edge of the range setting, and no constraint bounds `thickness` below. A value with a reason, so what reads it is undefined and `check` fails; the writer adds the bound. It treats the range as you ruled a count that runs out ("a stored reason that names the setting"), and no setting then decides a design. At least two tracked test fixtures change from a value to no value." Shown on `AutoMinimize`: "no value; reason: none found; the search reached the lower edge of the range setting (1 um), and no constraint bounds thickness below". With `constraint thickness >= 2mm` added: 2 mm.
- Basis: RULED (the values and what "none found" names). FOLLOWS (`AutoMinimize/constraint[0]`: what reads an unknown with no value is undetermined, F3, 2026-12-09).
- Today: `crates/reify-cli/tests/fixtures/auto_minimize.ri` is this source (with `structure` for `structure def`), and `crates/reify-cli/tests/harness_cli/cli_eval_auto_resolve.rs::eval_resolves_auto_param_via_default_solver` asserts that `reify eval` exits 0 with a `thickness` that is a number above 0 and at most 5 mm, the same line in two runs; it changes at the switch (the plan's 5.12).
- Needs: measure, objective, solve-report, settings, real-search

```ri
structure def AutoMinimize {
    param thickness : Length = auto
    constraint thickness < 20mm
    minimize thickness
}
structure def AutoMinimizeBounded {
    param thickness : Length = auto
    constraint thickness < 20mm
    constraint thickness >= 2mm
    minimize thickness
}
```

| Path | Expect |
|---|---|
| AutoMinimize.thickness | value undefined: none found; the decision carries the edge of the range setting ("the range of a real unknown on a side no constraint bounds", its lower edge 1 µm for a length) and the missing bound: no constraint bounds `thickness` below |
| AutoMinimize/constraint[0] | undetermined |
| AutoMinimize, `check` | fails |
| AutoMinimizeBounded.thickness | 2 mm (decided); with the searches, within the tolerance the search states |

- Under the options not picked: "The edge of the range, with a warning" (1 µm with a warning); "Not built yet, as drafted".
- The dropped root. The first catalogue seat's `OneSided { param t : Length = auto   constraint t >= 5mm }`, an unknown bounded on one side with no objective, is a compile error today, so it is not carried here: `crates/reify-compiler/src/compile_builder/post_passes/one_sided_auto.rs` (task #6692) refuses a strict `auto` that its template's own constraints provably bound on one side only, with code `ConstraintNonUnique` and "no constraint bounds `OneSided.t` above" (the language specification's 9.3). That pass abstains on a template that writes an objective, which is why `AutoMinimize` compiles. Specification 2.3 proposes "none found" also "where the default runs to that edge, which the compiler refuses already where it can prove it"; no entry here carries a one-sided `auto` that the compiler cannot prove.
- Candidates: no: real-valued. None listed for either root: a listed run of `AutoMinimize` would decide its least listed value, which is the listed problem's answer. The entry runs with the searches only.
- Existing entry: none.
- Parse: exit 0.

### objective-undetermined-under-fitting-trial

- Tests: what a solve answers when its objective cannot be evaluated under a fitting candidate's trial, for a cause no unknown can affect.
- From: specification Part 5 point 4 ("`minimize t * load` with `load` missing"). Source is the models seat's, on the `Bracket` of Q2.
- Rests on: PROPOSED. Specification Part 5 point 4: "Until ruled, the solve answers the failure "not built yet"."
- Basis: PROPOSED.
- Needs: gap-origins, objective

```ri
structure def Bracket {
    param load : Force
    param t : Length = auto
    constraint t >= 3mm
    constraint t <= 12mm
    minimize t * load
}
```

| Path | Expect |
|---|---|
| Bracket.t | PROPOSED failure "not built yet" until the point is ruled (specification Part 5 point 4). Every `t` from 3 mm to 12 mm fits (specification 2.1) and the objective is undefined under every trial; the meaning is open |

- Candidates: no: other reason (no answer among the three is expected).
- Existing entry: none.
- Parse: exit 0.

### equality-met-as-closely-as-possible

- Tests: among fitting candidates, one that brings the two sides of an `==` closer is better, before any objective; the tolerance stays what `check` accepts.
- From: rulings, third dialog of 2026-12-12 ("The rule for `==` when a solve chooses"); specification 2.2, "First".
- Rests on: Leo picked "As close as possible (Recommended)". The option: "Among fitting candidates, one that brings the two sides of an `==` closer together is better, before any objective." Shown: "`x == 20mm` alone, where every `x` from 19.999 mm to 20.001 mm satisfies the constraint, gives 20 mm; with `constraint x >= 20.0005mm` added, 20.0005 mm, and `check` reports both satisfied."
- Basis: RULED. Checked in the tree: `==` on lengths accepts a difference up to 1 micrometre (`crates/reify-core/src/scalar_tolerance.rs::scalars_equal`, `LENGTH_FLOOR_M`), and "Ordering comparisons are NOT toleranced" (that module's header; `crates/reify-expr/src/lib.rs::eval_cmp`), which is what makes 20.0005 mm the answer.
- Needs: measure, reference, real-search

```ri
structure def Eq      { let x : Length = auto   constraint x == 20mm }
structure def EqBound { let x : Length = auto   constraint x == 20mm   constraint x >= 20.0005mm }
structure def EqStrict { let x : Length = auto   constraint x == 20mm   constraint x > 20mm }
```

| Path | Expect |
|---|---|
| Eq.x | 20 mm (decided); with the searches, within the tolerance the search states |
| EqBound.x | 20.0005 mm (decided); with the searches, within the tolerance the search states |
| EqBound/constraint[0], EqBound/constraint[1] | satisfied |
| EqStrict.x | PROPOSED (specification 2.3, "Just inside a strict bound", last sentence; Part 5 point 14): decided, above 20 mm and at most 20.001 mm, with the note that the bound is strict; runs with the searches only |
| EqStrict/constraint[0], EqStrict/constraint[1] | satisfied |

- Note: for a length the tolerance a search states is the micrometre of `==` (specification Part 3, "Real values"), wider than the 0.5 µm between 20 mm and 20.0005 mm, so with the searches the value row cannot tell them apart; the verdict row `EqBound/constraint[1]` satisfied is what does.
- Under the option not picked: not stated.
- Candidates: partly. `Eq.x`: yes, 19.9995mm, 20mm, 20.0005mm, 20.002mm (20.002 mm breaks `==`; 20 mm meets it exactly). `EqBound.x`: no: real-valued (closest at an inequality's bound); illustrative, the same list, which gives 20.0005 mm.
- Existing entry: none.
- Parse: exit 0.

## Part 3. Nesting, recursion, loops, parts

### nested-only-fitting-point

- Tests: an owner's unknown given to a child whose own solve finds a value at one argument only is decided at that argument.
- From: sitting Q8 model N and Q13 (the row "Nesting where the only feasible point cannot be found by trying values"); addendum F1 (the beam model); design draft, table row "Beam N"; rulings, "By building the reference" (shown: "48 mm and 2 mm"); the plan's 5.6 step 4.
- Rests on: Q8, first dialog of 2026-12-12: Leo picked "Nesting is the meaning (Recommended)". Shown: "beam N, 48 mm and 2 mm nested and merged". F1, 2026-12-09, shown: "the beam model, 48 mm and 2 mm or a report naming the coupling". Q13, second dialog of 2026-12-12, "That line (Recommended)": "Reported at first, found by a later leaf: nesting whose only fitting point cannot be found by trying values (48 mm and 2 mm)."
- Basis: RULED.
- One answer for the reference, another for the searches (the plan's 5.11): the reference, handed 48 mm, decides it; the searches answer "none found" naming the tie until the word `nested-point` is built (leaf τ), whose signal is that they answer 48 mm and 2 mm too.
- Needs: measure, reference, solve-report, real-search, nested-point

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k == 2mm   constraint len + k == 50mm }
structure def Asm  { sub a : Beam { len = auto } }
```

| Path | Expect |
|---|---|
| Asm.a.len | 48 mm (decided), by the definition and the reference; with the searches once `nested-point` is built, within the tolerance the search states |
| Asm.a.k | 2 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |
| Asm.a/constraint[1] | satisfied |
| Asm.a.len, the searches before `nested-point` is built | none found, naming the coupling `len + k == 50mm` (the plan's 5.6 step 4 and leaf λ's signal; sitting Q13; addendum F3 says this is a "not decided" value, not a declined shape) |

- Under the option not picked: merge: 48 mm and 2 mm (sitting Q8). F1 option B: every `len` passes, "not unique" (addendum F1 table).
- Candidates: yes. `Asm/auto[a.len]`: 40mm, 48mm; `Asm.a.k`: 10mm, 2mm. The answer meets both `==` exactly.
- Existing entry: same, `unknowns/owner-unknown-found-where-child-feasible` (same source, pinned 48 mm and 2 mm).
- Parse: exit 0.

### nested-child-middle-shapes-parent-answer

- Tests: under nesting the child decides its own unknown by its own default given the argument, and the parent's answer follows from that rule; merging the two owners' unknowns gives other answers.
- From: sitting Q8 model H and "H with `>= 10mm`"; design draft, table row "Beam H"; specification 2.4; rulings, "By building the reference" (shown: "60 mm and 30 mm").
- Rests on: Q8, first dialog of 2026-12-12, "Nesting is the meaning (Recommended)". Shown: "beam H, 60 mm and 30 mm nested against 65 mm and 30 mm merged; beam H with `>= 10mm`, 73.3 mm and 36.7 mm nested against 70 mm and 40 mm merged; "The answer is the nested one on all three.""
- Basis: RULED. The numbers rest on the middle (the child's `k` = `len` / 2; the parent's `len` in `AsmH10`), whose exact definition is the objectives design's (#11678); specification 2.2, "Third"'s PROPOSED middle gives both, and 73.3 mm re-derives from it (the smallest slacks `a.k - 10mm` = `len`/2 − 10 mm and `100mm - len` are equal at `len` = 220/3 mm). In `AsmH` the parent's `a.k == 30mm` fixes `len` by `==` closeness (specification 2.2, "First").
- Needs: measure, reference, objective, real-search, default-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k >= 0mm   constraint k <= len }
structure def AsmH { sub a : Beam { len = auto }   constraint self.a.k == 30mm   constraint self.a.len <= 100mm }
structure def AsmH10 { sub a : Beam { len = auto }   constraint self.a.k >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| AsmH.a.len | 60 mm (decided); with the searches, within the tolerance the search states |
| AsmH.a.k | 30 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |
| AsmH10.a.len | 73.3 mm (220/3 mm, decided); with the searches, within the tolerance the search states |
| AsmH10.a.k | 36.7 mm (110/3 mm, decided, by `a`'s own solve); with the searches, within the tolerance the search states |

- Under the option not picked: merged into one solve at the parent: `AsmH` 65 mm and 30 mm; `AsmH10` 70 mm and 40 mm (sitting Q8 table).
- Candidates: no: real-valued (the child's `k` is a middle). Illustrative for `AsmH`: `AsmH/auto[a.len]`: 20mm, 60mm, 120mm; `AsmH.a.k`: 10mm, 30mm, 60mm (under 20 mm only 10 mm fits, so `k == 30mm` is violated; under 120 mm `len <= 100mm` is violated; under 60 mm the listed middle is 30 mm).
- Existing entry: same, `unknowns/child-default-objective-shapes-parent-answer` (`AsmH`, same source as `Asm`, pinned 60 mm and 30 mm; Last part B). `AsmH10`: none.
- Parse: exit 0.

### recursion-levels-count-for-outer-unknown

- Tests: each level of a recursive sub is an instance like any other, so its constraints count for an unknown passed into the recursion.
- From: sitting Q9; design draft, table row "Recursion"; rulings, "By building the reference" (shown: "40 mm"); specification 2.1 (a trial that runs into the depth limit).
- Rests on: Q9, dialog of 2026-12-10: Leo picked "No special rule: 40 mm (Recommended)". Shown on `RecTree` under `Top`: "`s` = 40 mm; and that a trial that runs into the depth limit is turned down like any other".
- Basis: RULED.
- Needs: counts, measure, reference, objective, real-search

```ri
structure def RecTree {
    param span : Length
    param depth : Int = 2
    constraint span >= 10mm
    sub child : RecTree where depth > 0 { span = self.span / 2   depth = self.depth - 1 }
}
structure def Top { let s : Length = auto   sub tree = RecTree(span: s)   minimize s }
```

| Path | Expect |
|---|---|
| Top.s | 40 mm (decided); with the searches, within the tolerance the search states |
| Top.tree.child.child.span | 10 mm (a quarter of `s`; with the searches, within a quarter of that tolerance) |
| Top.tree/constraint[0], Top.tree.child/constraint[0], Top.tree.child.child/constraint[0] | satisfied |
| Top.tree.child.child.child | absent |

- Under the option not picked: keep spec 8.9's sentence: if the first level still counts, `s` = 10 mm with the two lower levels violated; refuse it for now: a compile error (sitting Q9).
- Candidates: no: real-valued (`minimize s` at the edge the third level makes). Illustrative: `Top.s`: 20mm, 40mm, 80mm.
- Existing entry: same, `unknowns/solve-across-recursive-instance-left-open` (same source; pins the structure, holds `s` and every verdict open for #10610; Last part A).
- Parse: exit 0.

### loop-between-solves-is-cycle

- Tests: two sibling solves that each need the other's answer before their first trial answer "cycle", whichever is asked first; written as one owner's unknowns at the use site, they are one problem with a value.
- From: sitting Q10; design draft, table row "Two sibling beams"; specification 2.5; the plan's 5.8 ("The report for a loop") and scenario K3 (which names this entry).
- Rests on: Q10, second dialog of 2026-12-12: Leo picked "Cycle now; a later step (Recommended)". The option: "A loop answers "cycle", the same whichever solve is asked first, with a report that names the solves and the reads that close the loop and says how to decide both in one place." Shown: "the two sibling beams answer "cycle"; the report; the rewrite with `k = auto` in each sub's braces, under which "Asm then chooses both by its own objective (here 66.7 mm each), which need not be what the loop would give"".
- Basis: RULED.
- Needs: groups, measure, reference, solve-report, real-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k == 100mm - len / 2 }
structure def Asm  { sub a : Beam { len = self.b.k }   sub b : Beam { len = self.a.k } }
structure def AsmJoint { sub a : Beam { len = self.b.k   k = auto }   sub b : Beam { len = self.a.k   k = auto } }
```

| Path | Expect |
|---|---|
| Asm.a.k | failure cycle, in either order of request |
| Asm.b.k | failure cycle |
| Asm, report | names the solves of `a` and `b`, the reads `len = self.b.k` and `len = self.a.k`, and says to write `k = auto` in each sub's braces (built by the report node beside each solve, the plan's 5.4 and 5.8) |
| AsmJoint.a.k | 66.7 mm (200/3 mm, decided); with the searches, within the tolerance the search states |
| AsmJoint.b.k | 66.7 mm (200/3 mm, decided); with the searches, within the tolerance the search states |

- Under the option not picked: none offered; specification 2.5 says a solver may answer either "cycle" or the one set that fits (66.7 mm each) by the ruling of 2026-12-07. No warning from declarations in this plan (rulings Q10).
- Candidates: partly. `Asm`: yes, `Asm.a.k`: 50mm, `Asm.b.k`: 75mm (none is tried). `AsmJoint`: no: real-valued (200/3 mm has no exact decimal or binary form; the shown value is rounded). Note: the option says "by its own objective"; `AsmJoint` writes none, and its two `==` fix the answer.
- Existing entry: same, `unknowns/sibling-or-self-result-arguments-cycle` (`Asm`, same source, pinned cycle; also a self-loop `Loop`). `AsmJoint`: none.
- Parse: exit 0.

### absent-link-splits-unknowns-into-parts

- Tests: an unknown with no value that fits does not take the value of another unknown linked to it only by an absent constraint; planning still puts both in one group.
- From: design draft, table row "`a` with no value that fits, `b == 7mm`, linked only by a constraint under a false guard"; sitting Part 3 smaller point 2; specification 1, "Group", "Link" and "Part". The source is the models seat's: the design draft describes the model and gives no source.
- Rests on: Part 3's smaller points, dialog of 2026-12-10: Leo: "2-4 LGTM." Point 2 as put: "One failed part does not take the others with it: a solve leaves out what is absent, solves each part that is then independent on its own, and gives each unknown its own decision (the old engine does the opposite)." Point 4: "Planning adds, per instance, a node that splits its unknowns into groups from declarations alone, and one solve per group." The guard `link` reads a root parameter with a value that no unknown can affect, so the constraint is absent before the first trial, which is when specification 1, "Link", judges absence (PROPOSED there; this model needs no more than the ruled split, since no candidate can change the guard). The group is formed from declarations alone, with every guard taken as "present if" (the plan's 5.3).
- Basis: FOLLOWS.
- Today: the old engine does the opposite (sitting Part 3 point 2, run).
- Needs: counts, groups, measure, reference, solve-report, real-search

```ri
structure def S {
    param link : Bool = false
    let a : Length = auto
    let b : Length = auto
    constraint a >= 5mm
    constraint a <= 3mm
    constraint b == 7mm
    constraint a + b <= 100mm where link
}
```

| Path | Expect |
|---|---|
| S, groups | one group, `a` and `b` |
| S.b | 7 mm (decided); with the searches, within the tolerance the search states |
| S.a | value undefined (no value fits: `a >= 5mm` and `a <= 3mm`) |
| S/constraint[2] | satisfied |
| S/constraint[3] | absent |
| S/constraint[0], S/constraint[1] | undetermined |
| S/summary | violated 0, undetermined 2, failed 0 |

- Under the option not picked: a group that fails as a whole (the old engine): `b` no value too.
- Candidates: yes. `S.a`: 2mm, 4mm, 6mm; `S.b`: 6mm, 7mm.
- Existing entry: related, `unknowns/absent-sub-unknown-left-out-of-solve`.
- Parse: exit 0.

## Part 4. Searches, settings and cost

### discrete-and-real-unknowns-in-one-part

- Tests: a boolean and a real unknown tied by one constraint are one part, and a written objective chooses both.
- From: the tracked fixture `tests/prd-gate/fixtures/discrete_mixed.ri` (its definition kept, the `module` line dropped); the plan's 5.12, row "Discrete and real unknowns in one part" (leaf ξ).
- Rests on: specification 1 ("Link" and "Part"; ruled for the split by absence, 2026-12-10, "2-4 LGTM"), 2.2, "Second", case 1 ("the terms of the objectives written in the owner's own definition"; ruled, 2026-12-09, "Its own design, soon (Recommended)") and 2.3. Derivation: `constraint[0]` reads both `up` and `t`, so it is a link and they are one part. With `up` true every `t` from 3 to 10 fits; with `up` false every `t` from 5 to 10. `minimize t` makes (true, 3) better than every other fitting candidate, so there is one best candidate and both unknowns are decided.
- Basis: FOLLOWS.
- Today: `crates/reify-eval/tests/harness_engine/discrete_mixed_e2e.rs::discrete_mixed_resolves_up_true_with_t_resolved` pins `up` true and `t` within 3 to 10 ("`t`'s exact value is not asserted: the inner continuous solve owns it"); `::discrete_mixed_resolves_identically_across_evals` pins two evaluations bit-identical.
- Needs: measure, reference, objective, discrete-search, real-search, mixed-search

```ri
structure DCM4 {
    param up : Bool = auto
    param t : Real = auto
    constraint t >= (if up then 3.0 else 5.0)
    constraint t <= 10.0
    minimize t
}
```

| Path | Expect |
|---|---|
| DCM4.up | true (decided) |
| DCM4.t | 3 (decided); with the searches, within the tolerance the search states |
| DCM4/constraint[0], DCM4/constraint[1] | satisfied |

- Candidates: no: real-valued (`t` is `minimize` at a bound; `up` is listed exhaustively). Illustrative: `DCM4.up`: true, false; `DCM4.t`: 3.0, 5.0, 10.0.
- Existing entry: none (the fixture is outside the corpus).
- Parse: exit 0 (the definition uses the fixture's keyword `structure`, without `def`).

### unknown-of-a-type-with-no-candidates

- Tests: an unknown of a type no search enumerates is decided where an `==` pins it to a value its part cannot affect, and otherwise answers "none found", a value with a reason, saying that no search has candidates for it, so `determined` of it is false.
- From: the plan's 5.6 (leaf κ₂: "An unknown of any type that an `==` pins to a value its part cannot affect has that value as its one candidate"; "An unknown for which no candidates can be derived (an integer bounded on one side; a text or a structure that nothing pins) answers "none found", and says that no search has candidates for it"), 5.12 (the row "An unknown of another type") and decision D11 item 6. Sources cut down from `tests/prd-gate/fixtures/dic_string_auto.ri` (`Text`, its `DicStringAuto` renamed, the `module` line dropped) and `crates/reify-cli/tests/fixtures/stdlib_sim_ready_material_active.ri` (`Material` and `Part`, with `width` and the stdlib purpose dropped, and a `let` reading `determined(mat)` in place of the purpose's test).
- Rests on: PROPOSED (the plan's 5.6 and D11 item 6). That an unknown with no answer is a value with a reason and not a failure is ruled (2026-12-09, F3, "A value (Recommended)": "the solve answers a value giving each unknown its own decision or its own reason").
- Basis: PROPOSED.
- Today: no test asserts anything of `dic_string_auto.ri`: it is the probe of the declared-intent plan (`docs/prds/v0_6/declared-intent-consumption-accounting.md`, signal B4), whose baseline was `s undef (solve failed: infeasible)` with a misleading residual. `crates/reify-cli/tests/harness_cli/cli_purpose_stdlib.rs::simulation_ready_auto_material_guard_active_violates` asserts that `reify check --purpose simulation_ready=Part` on the Material fixture exits non-zero and prints "Some constraints violated.", because `mat` is `auto` and so not determined.
- Needs: solve-report, discrete-search

```ri
structure def Text { param s : String = auto   constraint s == "acme" }
structure def Material { param density : Real = 7850.0 }
structure def Part { param mat : Material = auto   let known = determined(mat) }
```

| Path | Expect |
|---|---|
| Text.s | "acme" (decided) |
| Text/constraint[0] | satisfied |
| Part.mat | value undefined: none found; the decision carries that no search has candidates for an unknown of this type |
| Part.known | false |

- Candidates: no: other reason. None listed: the entry tests what the discrete search derives (one candidate from the `==`; none for a structure nothing pins), and runs with the searches only.
- Existing entry: none (both sources are outside the corpus).
- Parse: exit 0. Compile not checked: `Part` is cut down from a fixture that compiles with `structure` and the stdlib import.

### real-answer-near-zero

- Tests: a real unknown of a dimension other than length whose best value is zero is decided, and two searches from different starting points agree on it within the tolerance a search states.
- From: specification Part 3, "Real values", and Part 5 point 8. Found by the second critic: the tolerance of `==` for a dimensionless value is 1e-12 near zero, which two simplex searches cannot be asked to agree to.
- Rests on: PROPOSED (the floor of 1e-9 in SI units for a dimension other than length).
- Basis: PROPOSED.
- Needs: measure, objective, real-search, default-search

```ri
structure def Balance {
    param r : Real = auto
    constraint r >= -1
    constraint r <= 1
    minimize r * r
}
```

| Path | Expect |
|---|---|
| Balance.r | decided: 0 with the reference on the list below; with the searches, within 1e-9 of 0, and not "not unique" |

- Under the other reading: with the tolerance of `==` alone (1e-12 at zero), the second search of the plan's leaf μ lands a little away from the first and the unknown is reported "not unique", falsely.
- Candidates: no: real-valued. Illustrative, `Balance.r`: -1, -0.5, 0, 0.5, 1.
- Existing entry: none.
- Parse: exit 0.

### limit-reached-is-none-found-naming-the-setting

- Tests: a discrete unknown whose domain is larger than a setting of the plan's 5.10 set low answers "none found", naming the setting; with the setting raised, the same entry answers its value.
- From: the plan's 5.10 and scenario V5 ("each setting of 5.10 lowered on an entry: the answer changes to "none found" naming it, and back when it is raised"). The source is the plan session's.
- Rests on: the seven smaller points, third dialog of 2026-12-12: Leo picked "All seven stand", with "(3) Limits are settings: each count that ends a search, and each hidden range that changes answers (such as the default box of 1 micrometre to 10 m for a length), becomes a setting with today's value as its default; running out is a stored reason that names the setting." Part 3's smaller points, 2026-12-10, "2-4 LGTM", point 3: "what bounds a solve is its solver's work limits, which are settings, and running out is a stored reason naming the setting."
- Basis: FOLLOWS. The setting's name and how an entry writes it are the plan's (5.10, leaf ι).
- Needs: objective, solve-report, settings, discrete-search

```ri
structure def Count { param n : Int = auto   constraint n >= 1   constraint n <= 50   constraint n * 3 >= 20   minimize n }
```

| Run, `[settings]` | Path | Expect |
|---|---|---|
| "values in an integer's domain" = 10 | Count.n | value undefined: none found; the decision carries the setting "values in an integer's domain" and its value 10 (the domain from the bounds `n >= 1` and `n <= 50` holds 50 values) |
| "values in an integer's domain" = 100 | Count.n | 7 (decided) |

- Candidates: no: other reason (the entry tests a search's own limit; it lists no candidates and runs with the discrete search).
- Existing entry: none.
- Parse: exit 0. The two runs differ only in a setting; whether leaf α writes them as one entry with two `[settings]` runs or as two entries is α's.

### cost-objective-keeps-its-floor

- Tests: a `Money` objective over a unit's own continuous unknown, pressing against a strict bound, is held off the bound by the robustness floor of the language specification's 10.8, and says so.
- From: `examples/continuous_cost_min.ri` (the structure `CostMinBracket`, copied below without its comments); the plan's 5.7 (the row "A `Money` objective's margin, `cost_robustness_tradeoff`": "as specification 2.2 keeps them (leaf ν)").
- Rests on: specification 2.2, "Second", PROPOSED: "for an objective of dimension `Money` over the owner's own unknowns, the margin of the language specification's 10.8 and the form `cost_robustness_tradeoff` stand as written there: a candidate inside the margin is not among those compared." The language specification's 10.8: "When a scope's resolved objective is `Money`-dimensioned and the scope has at least one inequality constraint, the solver synthesizes a **robustness floor**: every inequality's signed slack must be at least a margin `m`", and "Applying the floor is loud, not silent: it emits a `RobustnessFloorApplied` Info diagnostic naming `cost_robustness_tradeoff(cost_expr, lambda)`". No ruling touched them.
- Basis: PROPOSED (specification 2.2's statement on `Money` objectives, which keeps the language specification's 10.8).
- Today: `crates/reify-eval/tests/continuous_cost_min_example_e2e.rs::continuous_cost_min_example_resolves_off_boundary_and_emits_info` asserts `thickness` strictly above 0.002 m and below 0.0025 m, exactly one `RobustnessFloorApplied` diagnostic whose message contains `cost_robustness_tradeoff`, no `RobustnessFloorInfeasible`, and no diagnostic of severity Error.
- Needs: measure, objective, solve-report, real-search, cost-forms

```ri
module continuous_cost_min

import std.units

structure CostMinBracket {
    param thickness : Length = auto(free)
    param unit_cost : Money = 5USD
    constraint thickness > 2mm
    minimize unit_cost * (thickness / 1mm)
}
```

| Path | Expect |
|---|---|
| CostMinBracket.thickness | decided; above 2 mm and below 2.5 mm (the bounds today's test asserts) |
| CostMinBracket/constraint[0] | satisfied |
| CostMinBracket, the floor | exactly one note that the robustness floor applied, naming `cost_robustness_tradeoff`; no note that the floor is infeasible; no error |

- Note: without the floor this part would be specification 2.3's "Just inside a strict bound" (ruled 2026-12-13, "Just inside the bound (Recommended)"): decided above 2 mm and at most 2.001 mm, with the note that the bound is strict. That value also lies within the bounds today's test asserts, so only the floor's note, and not the value row, tells the two apart. The floor of 10.8 holds the candidates inside the margin out of the comparison, so the best is the floored bound; that reading is the plan's 5.7 (the cost forms as they stand, leaf ν) and is not a ruling. Today's test says the value measured is 2.040 mm, the floored bound; only its asserted bounds are pinned here.
- Candidates: no: real-valued. No list is given: the floor's point rests on the cost margin, a setting of the plan's 5.10, and this catalogue does not invent its value.
- Existing entry: none (leaf α may point the corpus entry at the example instead of copying it).
- Parse: exit 0 (with the example's `module` and `import` lines).

### cost-robustness-tradeoff-sweeps-from-cost-to-middle

- Tests: the form `cost_robustness_tradeoff(cost, λ)` decides the cost's own best at λ = 1, the middle at λ = 0, and a value strictly between at λ = 0.5.
- From: `examples/cost_robustness_tradeoff.ri` (its four structures, copied below without their comments); the test that pins it, `crates/reify-eval/tests/cost_robustness_tradeoff_example_e2e.rs::example_lambda_sweep_cost_optimum_blend_centre`; the plan's 5.7 (the row on `cost_robustness_tradeoff`, leaf ν).
- Rests on: specification 2.2, "Second", PROPOSED (the `Money` statement quoted in `cost-objective-keeps-its-floor`: "the form `cost_robustness_tradeoff` stand[s] as written there"); `CentralityReference` and the λ = 0 anchor rest on the default, specification 2.2, "Third", PROPOSED, whose slack "as written" is the raw slack the example's header derives 31/3 mm from.
- Basis: PROPOSED.
- Today: that test asserts no diagnostic of severity Error; each of the four `thickness` values finite and strictly inside (1 mm, 15 mm); λ = 1 within 1e-5 m of 5 mm; λ = 0 within 1e-5 m of `CentralityReference` and of 31/3 mm; λ = 0.5 more than 1 mm above λ = 1, and λ = 0 more than 1 mm above λ = 0.5. Only those are pinned here.
- Needs: measure, objective, real-search, default-search, cost-forms

```ri
module cost_robustness_tradeoff

import std.units

structure TradeoffPureCost {
    param thickness : Length = auto(free)
    param unit_cost : Money = 5USD

    constraint thickness > 1mm
    constraint thickness * 2 < 30mm

    minimize cost_robustness_tradeoff(unit_cost * (thickness / 1mm + 25mm / thickness), 1.0)
}

structure TradeoffBlend {
    param thickness : Length = auto(free)
    param unit_cost : Money = 5USD

    constraint thickness > 1mm
    constraint thickness * 2 < 30mm

    minimize cost_robustness_tradeoff(unit_cost * (thickness / 1mm + 25mm / thickness), 0.5)
}

structure TradeoffRobust {
    param thickness : Length = auto(free)
    param unit_cost : Money = 5USD

    constraint thickness > 1mm
    constraint thickness * 2 < 30mm

    minimize cost_robustness_tradeoff(unit_cost * (thickness / 1mm + 25mm / thickness), 0.0)
}

structure CentralityReference {
    param thickness : Length = auto(free)

    constraint thickness > 1mm
    constraint thickness * 2 < 30mm
}
```

| Path | Expect |
|---|---|
| TradeoffPureCost.thickness, TradeoffBlend.thickness, TradeoffRobust.thickness, CentralityReference.thickness | each decided, and strictly above 1 mm and below 15 mm |
| TradeoffPureCost.thickness | within 0.01 mm (the test's 1e-5 m) of 5 mm |
| TradeoffRobust.thickness | within 0.01 mm of `CentralityReference.thickness`, and within 0.01 mm of 31/3 mm |
| TradeoffBlend.thickness − TradeoffPureCost.thickness | more than 1 mm |
| TradeoffRobust.thickness − TradeoffBlend.thickness | more than 1 mm |
| the file | no failure and no error |

- Candidates: no: real-valued. No list is given.
- Existing entry: none (leaf α may point the corpus entry at the example instead of copying it).
- Parse: exit 0 (with the example's `module` and `import` lines).

### floored-cost-objective-on-a-feasible-region-is-not-no-value

- Tests: a `Money` objective under the robustness floor, on a region where a point meets every constraint and the margin, never answers "no value fits".
- From: task #7632, its measured case (constraints `2*x > 60mm AND 2*x < HI` with `minimize 5 USD * (x / 1mm)`, one length `auto`; at `HI` from 62.5 mm to 200 mm the old floored solve held a point meeting every constraint and the floor, and returned `Infeasible`). The source is that case at `HI` = 200 mm, where the task measured a witness at 65 mm and the floored cost minimum near 30.6 mm. The plan's 11 (the row on #7632 and #7643: "#7632's measured case is a catalogue entry for leaf ν, which must answer "none found" with its best point where it cannot show there is no value").
- Rests on: PROPOSED. Specification Part 3, C2 ("A reason given is true"), which says no value fits only when none does; specification 2.2, "Second", the `Money` statement (PROPOSED); the plan's leaf ν ("Where it cannot be shown that no candidate meets the margin, the answer is "none found", with the best point").
- Basis: PROPOSED.
- Today: the old engine answers `Infeasible`, with the message `crates/reify-constraints/tests/robustness_floor.rs::wide_underivable_bracket_does_not_blame_a_satisfiable_margin` pins (task #7632).
- Needs: measure, objective, real-search, cost-forms

```ri
structure def Floored {
    param x : Length = auto
    param unit_cost : Money = 5USD
    constraint 2 * x > 60mm and 2 * x < 200mm
    minimize unit_cost * (x / 1mm)
}
```

| Path | Expect |
|---|---|
| Floored.x | not "no value fits" (decided, or "none found" with its best point; nothing more is pinned) |

- Candidates: no: real-valued. No list is given.
- Existing entry: none.
- Parse: exit 0. Compile not checked: the `and` of two comparisons is the task's own form; specification 2.6 proposes that writing it as two constraints changes no answer.

## Part 5. Kinds not built yet, and results that are not deterministic

### structure-controlled-by-same-solve-unknown

- Tests: an unknown inside structure that another unknown of the same solve controls answers the failure "not built yet" at first, and its eventual meaning is open.
- From: sitting Q13 (the row "An unknown inside structure that another unknown of the same solve controls", "1, in the corpus"); addendum F3 and "Notes on questions not yet asked"; specification Part 5 point 7; the plan's 5.3 (groups) and 5.12. Source: that corpus entry.
- Rests on: Q13, second dialog of 2026-12-12, "That line (Recommended)": "A failure "not built yet" at first: an unknown inside structure that another unknown of the same solve controls (1, corpus)". F3, 2026-12-09: "A shape the plan has not built yet still answers a failure, like every unbuilt thing today."
- Basis: RULED (the failure at first). PROPOSED (the definition's answer: specification Part 5 point 7, "Candidates and presence").
- Needs: groups

```ri
structure def Beam { param len : Length   constraint len >= 10mm   constraint len <= 10mm }
structure def Asm {
    let x : Length = auto
    constraint x == 20mm
    sub b : Beam where x > 15mm { len = auto }
}
```

| Path | Expect |
|---|---|
| Asm.x, Asm.b, Asm/auto[b.len] (first build) | failure "not built yet" at the group's solve, naming the kind and the plan's decision task for the next steps of solving power (its section 11); the rest of the design is answered (the plan's scenario H2) |
| Asm.x, Asm.b, Asm.b.len (meaning) | open (specification Part 5 point 7). The corpus entry's tracer note: `x` 20 mm, `b` present, `b.len` 10 mm |

- Under the option not picked: the sitting's Q13 had proposed "declined", answering "not decided" with a stored reason; the addendum replaced it with a failure.
- Candidates: no: other reason (the meaning is open; at first nothing is tried). The tracer's pair for later: `Asm.x`: 20mm; `Asm/auto[b.len]`: 10mm.
- Existing entry: same, `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open` (same source; pins compilation; `x`, `b`, `b.len` open; Last part A).
- Parse: exit 0.

### nondeterministic-result-duty-away-from-the-edge

- Tests: where every input within its declared tolerance leaves the problem feasible with the same constraints binding, two runs decide values within the solve's declared tolerance; at the edge either outcome is allowed.
- From: addendum question 15; rulings question 15; specification Part 3, C5. `peak_stress` is the documents' made-up FEA result, good to within 1 MPa; no such function exists.
- Rests on: the addendum's question 15, second dialog of 2026-12-12: Leo picked "The duty, away from the edge (Recommended)". The option: "Where every set of inputs within tolerance leaves the problem feasible with the same constraints binding, the solve succeeds and its value is within its own declared tolerance. Where inputs within tolerance disagree on whether the problem is feasible, nothing is promised." Shown: "away from the edge the two runs' values of `t` agree to within the solve's declared tolerance; at the edge (the 12 mm plate reading 399.6 MPa in one run and 400.3 MPa in the other) "Either outcome is allowed"".
- Basis: RULED.
- Needs: geometry (the instance plan's word; leaf υ, which has no word of its own), measure, objective, real-search

```ri
structure def Bracket {
    param t : Length = auto
    constraint t >= 2mm
    constraint t <= 12mm
    constraint peak_stress(t) < 400MPa
    minimize t
}
```

| Path | Expect |
|---|---|
| Bracket.t, two runs, inputs within tolerance, away from the edge | both decided; the two values agree within the solve's declared tolerance |
| Bracket.t, at the edge (12 mm reads 399.6 MPa in one run, 400.3 MPa in the other) | either outcome allowed (one run decides, the other finds none) |

- Under the option not picked: no duty: any two values, or one fails, nothing tested; the duty everywhere: "cannot be met by a useful solve" (addendum 15 table).
- Candidates: no: other reason (needs a result that is not deterministic with a declared tolerance; waits on the compute kinds; the rulings' "Owed at decompose" puts this test on the leaf that waits on them).
- Existing entry: none.
- Parse: exit 0.

---

## Models of the documents not carried

- Sitting Q12 and Q11 measurements (the beam with 10 × 10 and 100 × 100 listed candidates; formula chains of 1, 10 and 100): performance figures, not answers. The beam is carried as `nested-only-fitting-point` and `nested-child-middle-shapes-parent-answer`.
- Sitting Q13 rows without a model of their own: pose unknowns; connector parameters; type arguments written `auto`. The mixed fixture is carried as `discrete-and-real-unknowns-in-one-part`.
- The second tracked mixed fixture, `tests/prd-gate/fixtures/discrete_mixed_money.ri` (`DCM4Money`: the same problem with `minimize unit_cost * t`): its answer composes the robustness floor with a mixed part (`crates/reify-eval/tests/harness_engine/discrete_mixed_e2e.rs::discrete_mixed_money_twin_composes_the_robustness_floor` asserts `up` true, `t` within 1e-6 of 3.06, and one `RobustnessFloorApplied`). It needs `mixed-search` and `cost-forms`; the plan's leaf ξ names both fixtures in its signal, and leaf α may add it beside the first.
- Sitting Part 1 "Settled by building": the pinned entries `braces-guard-reads-writer-unknown` and `index-past-end-on-trial-rejects-candidate` are already corpus entries (the second carries the count model above).
- Task #6572's first case (an `auto` constrained only inside a `where` block, which the old engine's solver never sees): carried by the existing corpus entry `unknowns/guarded-auto-and-constraint-bear-when-present` (its root `GK`: `m` unguarded, `constraint self.m == 10mm` under `where g > 0.0`; pinned 10 mm, with candidates, `needs` `solve-forced`, so leaf ε₃ runs it with the reference). Its answer is the specification's (the constraint is present, counts and is a link). No entry is added. The task's second case (a nested else-arm) can run only after #10648 (the plan's 11).
- The ruling of 2026-12-13 on a strict bound says "The same with a `let` naming the bound, and for `maximize` under `<`. An integer under `>` has a best and is not affected." Those three forms were stated and not shown on a model; `objective-on-a-strict-bound-decided-just-inside` carries only the two models shown.
- Rulings Q9, "a trial that runs into the depth limit is turned down like any other", and specification 2.1's PROPOSED "the same for another limit or a kernel error that the candidate causes": stated rules with no source; the limit's value is a setting.
- Specification Part 5 points 6, 8, 9 and 11: stated without a model. Point 3 has its nearest models in `constraint-violated-at-every-value-still-counts` and `instance-made-through-function-value-taken-whole`; point 12 in `nested-only-fitting-point` (the searches' "none found" beside the reference's 48 mm) and `floored-cost-objective-on-a-feasible-region-is-not-no-value`.
- Rulings "elsewhere", 2026-12-08: the two toy loop designs on which 11 sets fit are in `docs/evaluation-core-ruled-examples.md`, not in these documents.

---

## Last part A. Existing entries whose open rows the rulings answer

Eight existing entries hold rows open for task #10610: the six left open, `RigB` of `braces/braces-constraint-reads-writer-scope`, and `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown`. Leaf α gives each row below its answer, or keeps it open and lists it for Leo (the plan's 5.11). Paths are those of the entries' own files. A real value below is exact for the reference and, where the entry is run with the searches, within the tolerance the search states.

| Entry | Path | Answer | Ruling, or what would settle it |
|---|---|---|---|
| `braces/guard-of-argument-reading-receivers-solve-left-open` | Asm.wide | failure cycle | FOLLOWS, by extension: 2026-12-08, "Reported Cycle." ("Everything a sub's solve is given, arguments and the writer's names alike, is read before its first trial."). The argument `t = 6mm where wide` is given under a guard that reads `Asm.wide`, which reads `Asm.a.w`, which `a`'s solve decides. The ruling names arguments and the writer's names; a guard of an argument is neither named nor excluded |
| | Asm.a.t | failure cycle | the same |
| | Asm.a.w | failure cycle | the same |
| `trial-infeasibility/input-absent-at-every-trial-left-open` | M.n | value undefined (no value fits); the reason names `vents[9].area >= 1mm`, undetermined at every candidate | 2026-12-09, "Turned down (Recommended)" (the count `n` affects where the gap starts, so every candidate is turned down) and "A value (Recommended)" (not a failure) |
| | M/constraint[2] | undetermined | the same |
| | M.vents, the other verdicts, M/summary | stays open: no ruling | building: leaf η (an undecided unknown in the summary), and what a count reads when its unknown has no value |
| `unknowns/solve-across-recursive-instance-left-open` | Top.s | 40 mm (decided); with the searches, within the tolerance the search states | 2026-12-10, "No special rule: 40 mm (Recommended)" |
| | Top.tree/constraint[0], Top.tree.child/constraint[0], Top.tree.child.child/constraint[0] | satisfied (spans 40, 20 and 10 mm) | FOLLOWS from the same |
| | Top/summary | violated 0, undetermined 0, failed 0 | FOLLOWS from the same |
| `unknowns/definition-objective-on-use-site-auto-open` | Asm.d/made[0].t | decided: above 5 mm and at most 5.001 mm, within the tolerance the search states; the decision carries a note that the bound is strict | FOLLOWS, from two rulings: 2026-12-09, "Yes: 5 mm (Recommended)" (`Plate`'s `minimize t` follows the unknown moved to the use site, `Asm` writing no objective) and 2026-12-13, "Just inside the bound (Recommended)" (under the strict `t > 5mm`, with nothing above, the objective presses on a strict bound). No list can reproduce it: the row runs with the searches only |
| | Asm/constraint[0] | satisfied | the same |
| `unknowns/undetermined-presence-in-solve-left-open` | Asm.x | 20 mm (decided); with the searches, within the tolerance the search states | 2026-12-08, "Decide from the rest", with 2026-12-09, "Turned down (Recommended)" (`use_b` is a cause `x` cannot affect, so the guarded constraint is left out) |
| | Asm/constraint[0] | satisfied | the same |
| | Asm/auto[b.len], Asm/summary | stays open: no ruling | Leo's ruling of the final text (gate θ₁) on specification 2.3's last paragraph ("One more case", PROPOSED in its second half, and in the entry `undetermined-presence-left-out-of-solve`: in no part, no decision, presence undetermined with cause `use_b`), and leaf η's count of an undecided unknown in the summary |
| `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open` | Asm.x, Asm.b, Asm.b.len | failure "not built yet" at first, naming the kind and the plan's decision task | 2026-12-12, "That line (Recommended)" ("A failure "not built yet" at first: an unknown inside structure that another unknown of the same solve controls (1, corpus)") |
| | the same, the final answer | stays open: no ruling | the decision task for the next steps of solving power (the plan's section 11); the tracer's note (20 mm, present, 10 mm) is not ruled |
| `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown` | AsmS.u | 20 mm (decided); with the searches, within the tolerance the search states | 2026-12-08, "By source, per constraint (Recommended)" (shown: "both forms `u` = 20 mm with `Plate`'s constraint violated") |
| | AsmS/summary, AsmV/summary | violated 1, undetermined 0, failed 0 each | FOLLOWS from the same |
| `braces/braces-constraint-reads-writer-scope` (`RigB`) | RigB.m.d | failure cycle | 2026-12-08, "Reported Cycle." (shown: "`RigB` a cycle") |
| | RigB.half | failure cycle | the same |

Rows answered: 17 of 20; rows that stay open: 3. The two rows of `unknowns/definition-objective-on-use-site-auto-open` were open in the first catalogue seat's version; the ruling of 2026-12-13 on a strict bound answers them. The entry's own `needs` holds `nested-solve`, which leaf ε₃ runs with the reference; its answer by this table needs `measure`, `objective`, `solve-report` and `real-search`, with no candidates listed.

## Last part B. The eleven entries that waited for a real solve

Each carries the word `solve-real`, which leaf α retires. In its place each needs the words below (rule: the header's), beside the instance plan's words it already lists. A real value that a search must find is exact for the reference and, with the searches, within the tolerance the search states.

| Entry | Needs, in place of `solve-real` | Pinned answers the rulings or the specification put in doubt |
|---|---|---|
| `braces/braces-constraint-bears-on-instance-auto` | counts, measure, objective, real-search, default-search | `Rig.motor.shaft_d` 17.5 mm is the middle of a range with one strict end, (15 mm, 20 mm]. It rests on the middle, specification 2.2, "Third" (PROPOSED, the objectives design's); Leo was shown the middle only in its simplest case (7.5 mm for 3 mm to 12 mm). The proposed middle measures slack as written, so the strict end does not move the interior answer. No ruling covers an answer that rests on the middle of a range with one strict end: the ruling of 2026-12-13 on a strict bound ("Just inside the bound") is about an objective that presses on it, and this part has no written objective |
| `made-instances/inline-or-wrapped-constructor-same-answer` | counts, measure, objective, real-search | none: `minimize u` at a closed bound, 3 mm. That a wrapped call answers as the inline one is the plan's 5.3 (PROPOSED), which names this entry |
| `trial-infeasibility/index-past-end-under-trial-infeasible` | gap-origins, objective, discrete-search | none: `minimize n` over an integer count, 3. A candidate whose trial reads past the end is turned down (2026-12-09, "Turned down (Recommended)"), which is the relation of leaf γ₂ |
| `unknowns/auto-in-constructor-argument-is-holders-unknown` | counts, measure, reference, objective, real-search, default-search | `Asm.d/made[0].t` 5.5 mm rests on the middle (PROPOSED, #11678) |
| `unknowns/auto-owned-by-writer-sub-and-value-alike` | counts, measure, objective, real-search, default-search | `TopS.asm.a.len` and `TopV.asm/made[0].a.len` 55 mm rest on the middle (PROPOSED, #11678) |
| `unknowns/child-default-objective-shapes-parent-answer` | measure, reference, objective, real-search, default-search | `Asm.a.k` 30 mm rests on the child's middle (`k` = `len`/2, PROPOSED, #11678); `Asm.a.len` 60 mm then follows by `==` closeness (ruled 2026-12-12) |
| `unknowns/definition-autos-only-checked-by-parent` | counts, measure, objective, real-search, default-search | `Asm.a.len` and `Asm.b.len` 55 mm rest on the middle (PROPOSED, #11678); the two violated verdicts hold for any rule that gives two identical problems one answer |
| `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown` | counts, measure, reference, real-search | none; Last part A gives its open rows |
| `unknowns/use-site-auto-borne-through-passed-value` | counts, measure, reference, objective, real-search, default-search | `Asm.c/made[0].t` 5 mm rests on the middle (PROPOSED, #11678) |
| `values/closed-value-auto-decided-inside-made-instance` | counts, measure, objective, real-search | none: `minimize t` at a closed bound, 3 mm; the holder's `c.t > 5mm` only checks (nesting, ruled 2026-12-12) |
| `values/value-carries-type-parameters-and-decided-values` | measure, objective, real-search | none from the rulings. It also needs what no word of this plan builds: a structure value carrying the values decided at or below it, which the instance layer answers `Unbuilt::OpeningDecidedValues` (`crates/reify-eval-instances/src/adapter/open.rs`; task #11465, pending), so it keeps waiting after this plan's words are built unless α tags it with that task's word |
