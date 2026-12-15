# Solving on the core: the catalogue of behavioural models

**Status:** frozen on the landing of task #11834, which turned its 51 entries into files. Four are carried by the existing entries of Last part A that the catalogue calls "same" for every root (`unknown-decided-beside-part-broken-whatever-it-is` by `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown`, `undetermined-presence-left-out-of-solve` by `unknowns/undetermined-presence-in-solve-left-open`, `recursion-levels-count-for-outer-unknown` by `unknowns/solve-across-recursive-instance-left-open`, `structure-controlled-by-same-solve-unknown` by `unknowns/guarded-sub-auto-controlled-by-owner-unknown-left-open`), one by `braces/braces-constructor-argument-auto-rejected` (`braces-constructor-auto-stays-compile-error`), and the other 46 are files of their own under the eight `solve-*` themes, named for this document's parts. Beside them, `solve-searches/discrete-and-real-unknowns-in-one-part-money` carries the second mixed fixture that "Models of the documents not carried" names. The maintained copy is `crates/reify-eval-instances/tests/corpus/`: one `<name>.ri` and one `<name>.toml` per entry in its theme's directory. Edit those files, never this document. The frozen version is of 2026-12-13: two critic rounds on the plan and the specification, and the rulings Leo gave the plan session on 2026-12-13 (two in its first dialog, three in its second, and two with his approval of the plan in its third), are behind it.

**Amended** on 2026-12-15 under Leo's rulings of 2026-12-13 to 2026-12-15 on objectives, given in the design sitting of task #11678 and recorded in the specification's Part 6 ("The objectives design, 2026-12-13 to 2026-12-15"). They replace the interim rules the frozen version was written under. The maintained copy stays the corpus files. This amendment is the one change to this document since the freeze, and leaf α₂ of the plan turns it into files: "The amendment of 2026-12-15", after "Counts", lists every entry it changed, renamed, emptied of its subject or added, and is α₂'s worklist. It was first written while eight points were out with Leo; he answered all eight the same day (the amendment session's dialogs, recorded in the specification's Part 6, "The amendment session, 2026-12-15"), and every row that rested on one now states his answer as its basis. Where the amendment rests on a point a gate brings to him, the row is built on the specification's PROPOSED reading and carries a tag naming the gate and its point of the specification's Part 5 (`[GATE θ₁, point 15]`), so that those rows can be found when he answers.

**What this is.** Each entry is a small `.ri` source and the answers it must give, by path, when solving runs on the new evaluation engine (`crates/reify-eval-core`, with the instance kinds of `crates/reify-eval-instances`). Leo ruled on 2026-12-12 how solving's meaning is settled: "By building the reference (Recommended)". The option as put to him: "The plan's first deliverables are the specification as a document, marked provisional, and a reference solver that only tries listed candidates through the engine. Every model of this sitting is a test of both." So every entry tests two things: the provisional specification `docs/solve-specification.md` ("specification 2.1" below means its section 2.1; "specification 2.2, 'Second'" means the paragraph "Second" of its 2.2; "specification 1, 'Link'" means the word "Link" of its Part 1), and whichever solver the entry's words name (the plan's section 5.6). A wrong expected answer here becomes a wrong test: a leaf that believes one is wrong disputes it and never edits it (the plan's section 6).

**Where the entries came from.** One entry per distinct model shown to Leo in the design session of 2026-12-08 to 2026-12-13, or stated in its documents, with variants folded into one entry as several roots; then models for kinds of problem the plan's section 5.12 builds that the session had no model for; then models the revised plan and specification name, and two from older tasks (#7632; #6572's first case is carried by an existing corpus entry, listed at the end). Answers are under every ruling up to and including the five of 2026-12-13 and, since the amendment, the rulings on objectives of 2026-12-13 to 2026-12-15. Parts 6 to 9 hold the models of the objectives sitting and of the amendment session. Provenance: the design session's files are on the workstation in `/home/leo/.claude/spawn-briefs/reify-solve-design-2026-12-08/`, and below they are "the sitting" (`SITTING.md`, its questions with their models), "the addendum" (`ADDENDUM-2026-12-09.md`), "the design draft" (`SEMANTICS.md`, third draft, which the specification replaces) and "the rulings" (`RULINGS.md`, Leo's words); the first draft of this catalogue was written by the plan session's models seat on 2026-12-13, brought to this form by its catalogue seat the same day, and revised by a second catalogue seat after the second dialog of 2026-12-13 and the revision of the plan and the specification. The amendment of 2026-12-15 re-traced every answer under the rulings on objectives. Its provenance: the objectives sitting's files ("the objectives rulings", `RULINGS.md`, Leo's words; "the objectives sheet", `SHEET.md`, the questions with their models). The amendment session's files are on the workstation in `/home/leo/.claude/spawn-briefs/sitting-2026-12-13/objectives-11678/` (`RULINGS.md`, the design sitting's record; `SHEET.md`; and under `prd-session/`: `RULINGS-2026-12-15-prd.md`, the amendment session's record, and `seats/`, each seat's return with its traces), and below they are cited by seat name (`design-claim`, `design-order`, `design-default`, `catalogue-tracer`), in the form "seat design-claim, section 5". What binds is restated in the specification and here; a seat file is the provenance of a trace, and no answer rests on a seat file alone. "Default point N" is point N of the objectives rulings' "smaller points on the default"; "smaller point N" is point N of their "Six smaller points on objectives"; "2a", "2b", "2c", "3a", "3b" are their questions.

## How to read an entry

- **Tests:** the behaviour, in one sentence.
- **From:** where the model appears. A model that appears in several places is one entry.
- **Rests on:** the ruling, quoted from the rulings with the date of the dialog and the option Leo picked, or PROPOSED naming the open point.
- **Basis:** RULED: this model with this answer was shown to Leo in an option he picked. FOLLOWS: not shown, derived from his rulings or from a ruled statement of the specification. PROPOSED: the answer rests on a statement the specification marks PROPOSED, on its Part 5 (open), or on the plan's own mechanism or decisions. GATE: PROPOSED in the specification, built as written, and brought to Leo at the named gate (`[GATE θ₁, point N]`, task #11844; `[GATE θ₂, point N]`, task #11858; N is the point of the specification's Part 5 the row belongs to); the row pins the PROPOSED reading and the entry says what the other reading gives. The rulings of the amendment session of 2026-12-15 are quoted as "the amendment rulings, 2026-12-15", with the option Leo picked; RULED there means the model was shown with that option, FOLLOWS that it was not. The tag stands in the Basis line and in each row that rests on it. Where roots or rows differ, the basis is given for each. A RULED basis covers the values and verdicts shown; the form a result takes (a `ranks` row, what a `settled by` names, a reason's name) is the plan's and the specification's (2.3, "PROPOSED, the form") whatever the entry's basis.
- **Answers:** path and expected answer. Path forms are the corpus's own (`Asm/constraint[0]`, `Asm.a/braces/constraint[0]`, `AsmV.d/made[0]/constraint[0]`, `Asm/auto[a.len]` for an unknown written at a use site, `Top/auto[m.leaf.t]` for one written by path, `Asm/summary`, `Asm/solves` for an instance's planning node). Answer words: a value with its unit; a decision (the plan's 5.8): "decided", with what the decision carries where the entry pins it: what settled it (`settled_by`: "pinned", where the `==` comparison left one value; an objective with its rank; or "the default", with its stretch, the two ends of the unbroken stretch of values that fit whose midpoint it took), and a note (`strict-bound`, the only kind: the frozen version's note kinds `container-objective-not-applied` and `robustness-floor-applied` and its warning `free-took-one` are gone, with the interim rules that gave them); "no value fits" (`value undefined (no value fits: ...)`); "not unique" (two best candidates shown); "none found" (with what stopped the search: a setting and its value; the edge of the range setting and the bound that is missing; or that no search has candidates for an unknown of its type); "presence undetermined"; and two reasons for an unknown with no value that a written objective gives: "objectives conflict" (naming the objectives of one rank that no candidate left is best for at once, and the rank) and "objective undetermined" (naming the term that cannot be evaluated and its cause). For a part, its ranks in order (`ranks`: each rank's terms, each with its writer, the line's text, its sense, and the sub in whose braces it is written where so; and what the rank did: narrowed, flat, not reached, conflict or undetermined). A verdict satisfied, violated, undetermined or absent; a violated or undetermined constraint's hint (each unknown it reads that is decided below, with the line that would claim it). A solve's failure "cycle", "blocked" or "not built yet" (with the kind and the task or leaf that builds it). A compile error, and a compile warning, each with the line it names. "open" means no ruling or specification text gives the answer; the owner is named. A real value is exact for the reference; a row that a search must answer says "with the searches, within the tolerance the search states" (specification Part 3, "Real values").
- **Under the option not picked:** the answers the options Leo turned down gave, where the documents state them. For a row marked GATE, the answer under the other reading.
- **Candidates:** the lists a reference solver tries in every combination (the plan's 5.6, step 1). "Adjacent" listed values are adjacent in order of value, whatever order a list is written in. **yes**: the reference, run on these lists, gives the expected answer AND that answer is the definition's over the whole domain for a reason that needs no comparison with an unlisted real value (every unknown discrete and listed exhaustively; a cycle met before any trial; a real value that is the only point meeting a set of `==` exactly; or every value turned down for a reason visible in the source). **yes, by halving [GATE θ₁, point 19]**: a real unknown the default chooses. The reference tries each listed value, and between a listed value that fits and a neighbour that does not it halves on the fit verdict down to the tolerance the search states; it takes the midpoint of the widest stretch so found and tries it once. A run of fitting values that reaches the first or last listed value answers "none found". So the list must hold a value that does not fit beyond each end of each stretch, and the fit verdict may change at most once between two adjacent listed values; the entry says whether its list meets that, and the answer is then the definition's within the tolerance the search states. This is the plan's decision (D15 and 5.6, step 1), not a ruling: Leo ruled on 2026-12-12 that the reference "only tries listed candidates", and on 2026-12-15 he was told, with "say if it is wrong", that the reference also tries values between two adjacent listed ones, and did not object. It is PROPOSED in the specification (Part 5, point 19) and comes to him at gate θ₁; hence the tag. Under the other choice that point names, a reference with no default, such a row answers "not built yet" in the reference run and is run with the searches only. **no: real-valued**: the answer is a best point over a continuum (a written objective, `==` closeness at an inequality's bound, a value just inside a strict bound, the end of what an objective leaves, or "none found" at the edge of the range); the list given is illustrative and reproduces the answer only because it contains it, and where no list can reproduce it none is given and the entry runs with the searches only. **no: other reason**: otherwise, with the reason. An entry's line says yes, partly (roots differ), or no.
- **Needs:** the words of the plan's section 12.2 that the entry needs before it can run, each owned by one leaf. The rule:
  - `counts` (leaf γ₁): the answer turns on which constraints count for an unknown, what an objective's terms tie, which unknowns fall into one part, or which objectives read an unknown directly (specification 1, "Counts", "Link", "Part" and "Reads directly"; the plan's 5.3).
  - `gap-origins` (γ₂): the answer turns on whether a part's unknowns can affect the cause of an undetermined verdict, or of an objective that cannot be evaluated, so that a candidate is turned down or the constraint is left out (specification 2.1; Part 5 point 4).
  - `groups` (δ): the entry pins an instance's groups; or a failure "not built yet" that planning gives a kind of problem the plan's 5.12 does not build; or a failure at the planning node of an instance with no unknown of its own (the plan's 5.4); or the report for a loop, which is built at the report node δ declares.
  - `measure` (ε₁): the answer reads a term of an objective under a trial, or compares fitting candidates by how far an `==` is from holding (specification 2.2, "First"); and every entry that needs `real-search`, `default-search`, `rooms-search` or `mixed-search`, whose search reads the measures (the plan's 5.6; the default's search locates a stretch's end where a comparison's measure changes sign, the plan's 5.6, "What a search reads under a trial").
  - `reference` (ε₂): the entry lists candidates and is run with the reference.
  - `objective` (ζ, as rewritten): the answer rests on which objectives a part's solve uses, their ranks and how they compare within a rank and between ranks, the terms of a sum, the reasons "objectives conflict" and "objective undetermined", or the reference's side of the default (specification 2.2, "Second" and "Third"; 2.3; 2.6; the plan's 5.6, step 1, and 5.7). A part's `ranks` row is leaf ζ's signal.
  - `solve-report` (η): the entry pins what a decision or a failure carries beyond its class (the plan's 5.8): the constraints a "no value fits" names, the two candidates "not unique" shows, an inner solve's reason, what settled a decided value and the stretch the default took, the note that a bound is strict, what an "objectives conflict" or an "objective undetermined" names, what stopped a search that answered "none found", the report for a loop, the decision "presence undetermined", a violated constraint's hint.
  - `settings` (ι): the entry sets a setting of the plan's 5.10, or its answer names one.
  - `discrete-search` (κ₂), `real-search` (λ), `default-search` (μ), `rooms-search` (μ₂), `mixed-search` (ξ), `nested-point` (τ): the searches must answer the entry's unknowns with no candidates listed: discrete unknowns, or an unknown of another type (the value an `==` pins, or "none found"); real unknowns by fitting, a written objective or `==` closeness, with a value just inside a strict bound and "none found" at the edge of the range setting; the default for one real unknown (the midpoint of the widest stretch that fits), or the verdict over real numbers on whether an unknown has the same value in every best candidate; the default for several tied real unknowns (rooms), which until μ₂ is built answers the failure "not built yet" naming it; discrete and real unknowns in one part; a nested point that trying values cannot find. A search's word gates the run with the searches (the plan's 5.11: "An entry is also run with the searches when it needs a search's word, with its candidates ignored").
  - `refused-forms` (ψ₁): the second output refuses `auto(free)` and `cost_robustness_tradeoff` with compile errors of its own.
  - `path-argument` (ψ₃): an argument written by path in a sub's braces, for a plain value, on the second output and the instance layer.
  - `claim` (ψ₄): `auto` written by path, the claimed unknown; which argument holds where two definitions write one parameter; what cannot be claimed; a claim through a guarded sub.
  - `decided-below` (ψ₅): the compile error "can choose nothing" (E1), the compile warning (W1) and the compile error for an objective that reads no unknown (E0), raised by the second output; the hint on a violated or undetermined constraint.
  - `tracked-sources` (ψ₆): the entries of theme `solve-sources`, which leaf ψ₆ adds, each a tracked source as it will read after the switch, with its answers by the rulings. No entry of this document needs it: ψ₆ writes those entries.
  - `geometry` (the instance plan's word, task #10611): the entry waits for the geometry and compute kinds. It is not a word of the plan's 12.2: its leaf υ, which waits on those kinds, has no word of its own.
  - The word `cost-forms` (leaf ν) is retired with that leaf: the margin for `Money` objectives and the tradeoff form are not built (objectives rulings, question 5).
  - Every word of a leaf whose behaviour the answer turns on is listed, even where the plan's order (its 12.3) already puts that leaf before another listed word's. An entry that needs none of these words says so.
- **Existing entry:** the corpus entry under `crates/reify-eval-instances/tests/corpus/` that carries this model: "same" (its `.ri` holds that root's definitions with the same constraints), "related" (a closely related entry only), or "none". It names corpus entries that were there before this catalogue; where a new entry is close to a file leaf α made from this catalogue, the line says "none" and names that file.
- **Parse:** every source of the frozen version was written to `/tmp/prd-gate-fixtures/solve-catalogue-2/<nn>-<name>.ri` (`<nn>` the entry's place in the frozen document) and parsed by `tree-sitter parse --quiet` from `tree-sitter-reify/`, after `scripts/tree-sitter-generate.sh` reported "up to date", with the session-isolated cache of `.claude/skills/prd/references/grammar-gate.md`. A probe with a deliberate syntax error exited 1. Every source the amendment added or changed was parsed the same way from `/tmp/prd-gate-fixtures/objectives-amendment/<nn>-<name>.ri` (`<nn>` the entry's place in this document as amended; an entry with several files adds `-<root>`), and its Parse line gives the exit code of that run. A source that writes an argument by path in a sub's braces (`leaf.t = auto`) does not parse today: the grammar's `param_assignment` takes one identifier as its name. It parses once leaf ψ₂ of this plan lands, which builds the path form's grammar, its mirror and its syntax tree (ruled 2026-12-15, "A leaf of the solve plan, now (Recommended)"; the option not picked, "Wait for #8061", would have waited on task #8061). The guarded form `t = auto where has_leaf` in a sub's braces parses today at one level, so `leaf.t = auto where has_leaf` waits on the dotted path only (entry `claim-through-a-guarded-sub`). For each such source the same source with the dotted lines removed was parsed too. Parsing is the grammar only: whether a source compiles is the leaf's to check, and entries say where that is in doubt.
- **Files:** a compile error or a compile warning is the file's. An entry whose roots must not all compile alike gives each root a file of its own, and says so.

## Counts

Rule: one entry per distinct model; models with no source and no stated answer are not counted (they are listed at the end). A root is a structure definition of an entry's source that no other definition of that source names.

Counts are of this document as amended; the frozen version's figure follows each in brackets.

- Entries: 82 [51]. The 51 of Parts 1 to 5, none removed: eleven renamed in place (the amendment's table), and 31 added in Parts 6 to 9 (the 31st, `two-roots-of-an-equality-are-not-unique`, after a critic's reading of the amendment). At the freeze: the 41 of the first catalogue seat's version, none removed (`best-not-attained-is-not-built-yet` became `objective-on-a-strict-bound-decided-just-inside`, and `part-objective-follows-unknown-moved-to-use-site` became `use-site-objective-through-a-let`, which the specification names), and 10 added (`counting-constraint-that-fails-blocks-the-solve` and `real-answer-near-zero`, which the second critic's findings asked for, and `left-out-constraint-still-ties`, `written-objective-on-a-bounded-unknown`, `objective-to-an-unbounded-side-finds-none-naming-the-range`, `container-objective-does-not-reach-child-unknown`, `objective-leaves-a-part-untouched`, `unknown-of-a-type-with-no-candidates`, and the two entries now named `cost-robustness-tradeoff-is-not-accepted` and `money-objective-on-a-feasible-region-is-decided-just-inside`).
- Roots: 182 [83] (174 before the critic's reading; it added `Unit`, `UnitBounded`, `Steps`, `AsmK2`, `AsmK2Both`, `TopV3Plain`, `TopXPlain` and `TopRPlain`, and moved four roots between entries), a root by the rule above, counted from the sources; in an entry of several files, per file. A definition named by a `fn` is not a root.
- Basis, by the entry's first-listed basis (the first of RULED, FOLLOWS, PROPOSED or GATE on its Basis line; an entry whose rows differ is counted once, under the basis it lists first): RULED 52 [28], FOLLOWS 17 [14], PROPOSED 10 [9], GATE 3 [0]. Before the critic's reading the figures were RULED 54, FOLLOWS 14, PROPOSED 11, GATE 2: three entries whose first-listed basis claimed a model shown and was not are now FOLLOWS (`objective-that-reads-no-unknown-is-a-compile-error`, `default-stretch-reaching-the-range-edge-is-none-found`, `free-auto-type-argument-and-placement-forms`), `pass-through-wrapper-adds-no-rank` went from PROPOSED to GATE (point 22), and `two-roots-of-an-equality-are-not-unique` was added, RULED. Entries whose rows carry a gate tag anywhere (a GATE item, or the reference's halving `[GATE θ₁, point 19]`) are more: the amendment's table lists the tags.
- Reference can run, by entry: yes on every root 23 [21]; yes, by halving, on every root 8 [0] (`[GATE θ₁, point 19]`: the reference's own finder for the default, whose lists the entries check); partly (roots or rows differ) 18 [5]; no: real-valued 19 [18]; no: other reason 14 [7]. Last part C gives the existing corpus entries whose lists the finder needs widened.
- Existing corpus entry, by the entry's first-listed relation: same model for at least one root 12 [12]; a related entry only 11 [7]; none 59 [32].
- Parse: every source the amendment added or changed was parsed from `/tmp/prd-gate-fixtures/objectives-amendment/`, after `scripts/tree-sitter-generate.sh` reported "up to date", with the session-isolated cache: 63 fixtures of 41 entries (an entry of several files has a fixture per file). 45 exit 0. 18 exit 1: 17 that write an argument by path in braces, which do not parse until leaf ψ₂ lands (ruled 2026-12-15), and the call form `Mid(leaf.t: auto)`, which is not accepted (ruled 2026-12-15, "Later, with a task"); each of the 18 with its dotted assignment or argument removed (`-nodots.ri`) exits 0. After the critic's reading, the fixtures added or rewritten (#54's `-guarded` and `-written-twice`, #55's three `-plain` files, #58, #71's `-beam` and `-beam-claimed`, #82) were parsed the same way, the run with `scripts/tree-sitter-generate.sh` reporting "up to date", and every fixture of the directory was parsed again; `56-...-plain.ri` went with the root it held. On 2026-12-15 `claim-through-a-guarded-sub` was rewritten and re-parsed (exit 1, its `-nodots.ri` exit 0), with two probes of a guarded assignment at one level in a sub's braces, both exit 0; the counts above are of fixtures, one per file, and do not count the probes. No `ERROR` or `MISSING` node in any tree that exited 0. The probe `00-probe-deliberate-syntax-error.ri` exited 1 with `ERROR` nodes. The other 41 entries' sources are unchanged since the freeze and keep its result [51 of 51 exit 0].

| Need | Built by | Entries |
|---|---|---|
| `counts` | γ₁ | 48 [23] |
| `gap-origins` | γ₂ | 10 [9] |
| `groups` | δ | 6 [4] |
| `measure` | ε₁ | 66 [40] |
| `reference` | ε₂ | 64 [38] |
| `objective` | ζ (rewritten) | 48 [27] |
| `solve-report` | η | 57 [22] |
| `settings` | ι | 4 [2] |
| `discrete-search` | κ₂ | 10 [8] |
| `real-search` | λ | 64 [39] |
| `default-search` | μ (rewritten) | 26 [10] |
| `rooms-search` | μ₂ (new) | 2 [0] |
| `cost-forms` | ν (cancelled) | 0 [3] |
| `mixed-search` | ξ | 4 [2] |
| `nested-point` | τ | 1 [1] |
| `refused-forms` | ψ₁ (new) | 3 [0] |
| `path-argument` | ψ₃ (new) | 7 [0] |
| `claim` | ψ₄ (new) | 6 [0] |
| `decided-below` | ψ₅ (new) | 5 [0] |
| `tracked-sources` | ψ₆ (new) | 0 [0]: leaf ψ₆ adds the entries of theme `solve-sources` |
| `geometry` (the instance plan's word) | task #10611; leaf υ | 1 [1] |
| none of these | runs today | 1 [1] |

An entry is counted once under each word it lists, in any of its files. `solve-report` rose by eleven after the critic's reading: the nine entries that pin what settled a value (`missing-root-parameter-constraint-left-out`, `conditional-constraint-left-out-where-undetermined`, `use-site-objective-through-a-let`, `container-claims-a-child-unknown-at-the-use-site`, `nested-child-middle-shapes-parent-answer`, `two-definitions-write-one-parameter-the-outermost-holds`, `claimed-and-unclaimed-instances-share-only-when-identical`, `call-form-claim-by-path-does-not-parse`, `objective-reading-an-unknown-decided-below-beside-its-own-warns`), `equality-met-as-closely-as-possible` (its `EqStrict.x` pins the note that a bound is strict), and the new `two-roots-of-an-equality-are-not-unique`. `instance-made-in-braces-belongs-to-writer` gained `objective` and `default-search`, its answer being the default's. `path-argument` and `claim` count entries; leaf ψ₃'s signal is the files that list `path-argument` and not `claim` (Part 6's opening). Leaf ψ₂ (the path form's grammar, mirror and syntax tree; ruled 2026-12-15, "A leaf of the solve plan, now") has no word: an entry whose source writes a path waits on it through `path-argument`. Last part B gives the words of the eleven existing entries that carried `solve-real`; they are not counted here. The counts were taken by a script over the document's entries (`### ` headings from "Part 1" to "Models of the documents not carried"), which gives the frozen figures when run on the frozen version.

## The amendment of 2026-12-15

Leaf α₂'s worklist: every entry the amendment changed, renamed, emptied of its subject or added, with its place in this document. "File" is the corpus file leaf α made from the entry, under `crates/reify-eval-instances/tests/corpus/`; α₂ renames a file with its entry and keeps the old name in its `provenance`. The new entries go under the plan's four themes, named for this document's Parts 6 to 9: `solve-claims` (Part 6), `solve-ranks` (Part 7), `solve-reports` (Part 8) and `solve-default` (Part 9); leaf ψ₆'s entries go under `solve-sources`. An entry of several files is several corpus entries. "Tags" names the gate items the entry's rows rest on, each with its point of the specification's Part 5 (`[GATE θ₁, point 19]` marks a list the reference halves on); "Ruled 2026-12-15" names the amendment rulings an entry now rests on (A1 the type-argument and placement forms, "Keep both as they are"; A2 "The outermost line holds"; A3 "Checked when evaluated"; A4 "Later, with a task"; B1 "Exact"; B3 "Only a real conflict"; D "A leaf of the solve plan, now"). When the amendment was first written these eight points were out with Leo; he has answered all eight. A critic's reading of the amended catalogue, the same day, added the rows for entries 15, 37 and 82 and changed others where the row says so: words a row needs that its entry did not list (`solve-report`), basis marks that claimed more than was shown, rows that rest on points 21 to 23 of the specification's Part 5, roots moved so that leaf ψ₃ has entries that need its word and not `claim`, and Last part C, the existing corpus entries the reference's finder for the default touches.

| # | Entry (was) | File today | What changed | Tags | Ruled 2026-12-15 |
|---|---|---|---|---|---|
| 9 | `missing-root-parameter-constraint-left-out` | `solve-left-out/` | answers unchanged; 7.5 mm now rests on 3a; `Bracket.t` settled by the default, with its stretch; its list brackets the stretch; needs gain `solve-report` | [GATE θ₁, point 19] |  |
| 10 | `conditional-constraint-left-out-where-undetermined` | `solve-left-out/` | `BracketElseFalse.t` 7.5 mm becomes 8.5 mm (3a names the change); `BracketElseTrue`'s other reading 5 mm or 4 mm; the slack note goes; needs gain `solve-report` | [GATE θ₁, point 19], [GATE θ₁, point 17] |  |
| 15 | `instance-made-in-braces-belongs-to-writer` | `solve-braces/` | answers unchanged (4 mm); each list widened to 3mm, 4mm, 5mm, so that the run of fitting values, 4 mm alone, does not reach a listed end (Last part C); needs gain `objective` and `default-search` | [GATE θ₁, point 19] |  |
| 22 | `use-site-objective-through-a-let` | `solve-objectives/` | `AsmB` PROPOSED becomes FOLLOWS (2a); root `AsmExpr` added, 1.5 mm and 3 mm (smaller point 6); needs gain `solve-report` |  |  |
| 23 | `part-objective-flat-in-a-taken-unknown-leaves-it-to-the-default` (was `child-objective-on-own-unknown-does-not-steer-parent`) | `solve-objectives/` | renamed: 2a reverses its test sentence; answers unchanged (0 mm, 55 mm, now by 2a and 2c); ranks row | [GATE θ₁, point 19] |  |
| 24 | `user-objective-ranks-before-the-used-parts-own` (was `objectives-from-two-places-on-one-solve-refused`) | `solve-objectives/` | subject gone: the failure "not built yet" naming #11678 becomes 100 mm and 100 mm (2b, model 4); root `Asm6` added, 50 mm and 50 mm (model 6); ranks rows |  |  |
| 25 | `default-settles-an-unknown-no-objective-reads` (was `use-site-objective-leaves-other-unknown-tied`) | `solve-objectives/` | `Asm.y` not unique becomes 5 mm (2c, model 5); basis RULED | [GATE θ₁, point 19] |  |
| 26 | `container-claims-a-child-unknown-at-the-use-site` (was `container-objective-cannot-choose-child-own-unknown`) | `solve-objectives/` | split: `Panel` and `Top` (the failure naming #11678) become compile errors and move to #70; their six rows go; `PanelAtUse` 10 and `TopPass` 3 mm stay; needs lose `groups` and gain `solve-report` |  |  |
| 27 | `container-objective-does-not-reach-child-unknown` | `solve-objectives/` | `auto(free)` becomes `auto`; the note `container-objective-not-applied` goes; `terms` cells become `settled_by`; no compile warning; "no note" FOLLOWS, the values stay RULED | [GATE θ₁, point 19] |  |
| 28 | `plain-auto-with-equal-best-values-not-unique` | `solve-objectives/` | root `S11` added (2c, model 9): not unique, 2 and 8 |  |  |
| 30 | `free-auto-on-a-value-is-a-compile-error` (was `free-auto-takes-one-and-says-so`) | `solve-objectives/` | subject gone: `auto(free)` on a value is a compile error (question 4); the warning `free-took-one` goes; a second file `PinsPlain`, not unique; the error on `Pins` FOLLOWS (no model with `auto(free)` was shown) |  |  |
| 31 | `objective-term-links-only-what-it-reads` | `solve-objectives/` | `FrameProd` no longer "until the objectives design rules" (smaller point 5); root `FrameScaled` added, `post` 2 mm (smaller point 1) |  |  |
| 32 | `objective-leaves-a-part-untouched` | `solve-objectives/` | `terms` cells become `settled_by`; `S.w` PROPOSED becomes FOLLOWS (2c); ranks rows | [GATE θ₁, point 19] |  |
| 35 | `objective-to-an-unbounded-side-finds-none-naming-the-range` | `solve-objectives/` | prose only: the one-sided default is now carried by #76 |  |  |
| 36 | `objective-undetermined-under-fitting-trial` | `solve-objectives/` | the failure "not built yet" becomes no value with the reason "objective undetermined" (smaller point 2); verdict, ranks and `check` rows; candidates yes |  | B3 |
| 37 | `equality-met-as-closely-as-possible` | `solve-objectives/` | answers unchanged; needs gain `solve-report` (`EqStrict.x` pins the note that the bound is strict) |  |  |
| 39 | `nested-child-middle-shapes-parent-answer` | `solve-nesting/` | `AsmH10` 73.3 mm and 36.7 mm become 60 mm and 30 mm (3a names the change); roots `AsmMid` and `AsmTenth` added, 55 mm each, their `k` rows FOLLOWS; `AsmH`'s child list widened to bracket the child's stretch (Last part C); needs gain `solve-report` | [GATE θ₁, point 19] |  |
| 43 | `discrete-and-real-unknowns-in-one-part` | `solve-searches/` | prose only: rests on 2a, not on "case 1" |  |  |
| 47 | `cost-objective-on-a-strict-bound-decided-just-inside` (was `cost-objective-keeps-its-floor`) | `solve-searches/` | subject gone: no margin (question 5); `auto(free)` becomes `auto`; above 2 mm and at most 2.001 mm with `strict-bound`; the note `robustness-floor-applied` and `cost-forms` go |  |  |
| 48 | `cost-robustness-tradeoff-is-not-accepted` (was `cost-robustness-tradeoff-sweeps-from-cost-to-middle`) | `solve-searches/` | subject gone: one root, a compile error (question 5); `TradeoffPureCost` and `TradeoffRobust` dropped; `CentralityReference` moves to #74 (8 mm, was 31/3 mm); `cost-forms` goes |  |  |
| 49 | `money-objective-on-a-feasible-region-is-decided-just-inside` (was `floored-cost-objective-on-a-feasible-region-is-not-no-value`) | `solve-searches/` | subject gone: no floor; above 30 mm and at most 30.001 mm with `strict-bound`, kept as #7632's regression; `cost-forms` goes |  |  |
| — | (not a `###` entry) | `solve-searches/discrete-and-real-unknowns-in-one-part-money` | `t` 3.06 becomes 3.0; the note `robustness-floor-applied` and `cost-forms` go ("Models of the documents not carried") |  |  |
| — | Last part B, five rows | the five files named there | prose only: answers that rested on the PROPOSED middle now rest on 3a; none changes |  |  |
| — | Last part C, 25 unknowns in 20 files | the files named there | each list widened so that the reference's finder brackets the stretch; two pinned answers change, both already rows of this table (#10 `BracketElseFalse.t` 7.5 mm to 8.5 mm; #25 `Asm.y` not unique to 5 mm); no other pinned answer changes | [GATE θ₁, point 19] |  |
| 52 | `claim-by-path-lets-a-container-decide-at-any-depth` | new, `solve-claims/` | model 1 with the claim, 3 mm; with no objective, 6 mm; the leaf's objective follows, 5 mm; the user's first, 9 mm | [GATE θ₁, point 19] | D |
| 53 | `two-walls-claimed-let-an-assembly-limit-count` | new, `solve-claims/` | model 2 claimed, 9 mm and 5 mm; claimed with no objective, "not built yet" naming leaf μ₂ (basis FOLLOWS), rooms 7.667 mm; unclaimed, 6 and 6, violated, with the hint | [GATE θ₁, point 19], [GATE θ₂, the rooms models] |  |
| 54 | `plain-value-by-path` | new, four files in `solve-claims/` | `mid.leaf.w = 7mm` gives 7 mm; an unknown hop is a compile error; `TopP1`, `TopP1off`, `TopP1guarded` (moved from #58) and `TopS4` 4 mm (moved from #56); every file needs `path-argument` only (leaf ψ₃'s signal) |  | A2, A3, D |
| 55 | `what-cannot-be-claimed-is-a-compile-error` | new, six files in `solve-claims/` | a `let` hop; a `let` last name; a list hop ("not accepted yet"); each for `auto` (needs `claim`, leaf ψ₄) and for a plain value (needs `path-argument` only, leaf ψ₃) |  | D |
| 56 | `two-definitions-write-one-parameter-the-outermost-holds` | new, two files in `solve-claims/` | `Root` 7 mm; `TopS1` 3 mm; `TopS4` moved to #54; needs gain `solve-report` |  | A2, D |
| 57 | `two-assignments-in-one-braces-body-warn-and-the-first-wins` | new, three files in `solve-claims/` | a warning, the first wins, for a name, a path and `auto` |  | D |
| 58 | `claim-through-a-guarded-sub` | new, `solve-claims/` | `TopG1` 5 mm; `TopG1off` compiles, `m/arguments` violated, the message saying to write `leaf.t = auto where has_leaf`; `TopG1guarded` silent; `TopG3` "not built yet" naming #11864; the plain-value roots moved to #54 |  | A3, D |
| 59 | `claimed-and-unclaimed-instances-share-only-when-identical` | new, `solve-claims/` | `Root8`: 3, 9, 6 and 6 (shared), 4 and 8 mm; needs gain `solve-report` | [GATE θ₁, point 19] | D |
| 60 | `call-form-claim-by-path-does-not-parse` | new, two files in `solve-claims/` | `Mid(leaf.t: auto)` does not parse; `Leaf(t: auto)` 3 mm; `TopV0`'s needs gain `solve-report` |  | A4 |
| 61 | `part-objective-steers-a-taken-unknown-through-its-own-answer` | new, `solve-ranks/` | 2a models A and B: 9 and 3 mm; 10 and 5 mm |  |  |
| 62 | `braces-objective-ranks-as-its-writers` | new, `solve-ranks/` | model 8, 9 mm; a braces objective on a claimed unknown beside the writer's own, objectives conflict |  | B3 |
| 63 | `objective-order-follows-belonging` | new, `solve-ranks/` | the chain, 9 mm; the `Flange` made in braces, 7 mm (4 mm under the other reading); sub and value, 3 mm and 3 mm | [GATE θ₁, point 19], [GATE θ₁, point 23] |  |
| 64 | `pass-through-wrapper-adds-no-rank` | new, `solve-ranks/` | 9 mm and 5 mm, wrapped or not (by depth 5 and 9; each objective taken alone, "objectives conflict") | [GATE θ₁, point 15], [GATE θ₁, point 22] |  |
| 65 | `two-parts-of-opposite-sense-in-one-rank` | new, `solve-ranks/` | `Beam`/`Peg` under the user's `maximize`, 50 mm and 50 mm; without it, both "objectives conflict" |  | B3 |
| 66 | `equally-good-is-exact-between-ranks` | new, `solve-ranks/` | the tilted model, `len` 100 mm and `y` 50.0001 mm, and `len` 100 mm with `maximize 1000 * y` |  | B1 |
| 67 | `objective-that-ties-claimed-unknowns-leaves-each-not-unique` | new, `solve-ranks/` | model 7 and its `Web` variant: each not unique |  |  |
| 68 | `objective-undetermined-takes-only-what-is-still-open` | new, `solve-ranks/` | model 4 with `rate` missing, 100 and 100 mm; `BracketW`, `t` and `w` no value (basis FOLLOWS), `v` 5 mm | [GATE θ₁, point 19] | B3 |
| 69 | `one-rank-with-two-senses-or-two-dimensions` | new, `solve-ranks/` | `Both` conflict; `TwoDims` 1 mm and 0.1 rad; `TwoDimsPull` conflict |  | B3 |
| 70 | `objective-that-can-choose-nothing-is-a-compile-error` | new, five files in `solve-reports/` | E1 on model 1 (the ruled text), `Panel`, two unclaimed walls, a value in a `let`, `Board` |  | A4 |
| 71 | `objective-reading-an-unknown-decided-below-beside-its-own-warns` | new, five files in `solve-reports/` | W1 on one wall claimed (8 and 6 mm), `Panel2` (55 and 1), a guard read, `AsmK2` (10 and 7.5 mm); `AsmK2Both`, no warning (10 and 5 mm); needs gain `solve-report` | [GATE θ₁, point 19], [GATE θ₁, point 21] |  |
| 72 | `objective-that-reads-no-unknown-is-a-compile-error` | new, `solve-reports/` | E0 on `Inert` (basis FOLLOWS) |  |  |
| 73 | `limit-that-holds-gives-no-hint` | new, `solve-reports/` | a limit that holds, no hint; an undetermined limit, the hint | [GATE θ₁, point 19] |  |
| 74 | `default-is-the-middle-of-the-widest-stretch-that-fits` | new, `solve-default/` | the one-unknown models of 3a and the default's points 1 and 2, `Pinned` 20 mm, `CentralityReference` 8 mm (basis FOLLOWS) | [GATE θ₁, point 19] |  |
| 75 | `default-where-an-objective-leaves-part-of-a-stretch` | new, `solve-default/` | 40 mm (or 25 mm) | [GATE θ₁, point 17] |  |
| 76 | `default-stretch-reaching-the-range-edge-is-none-found` | new, `solve-default/` | `2 * t >= 10mm` "none found" (the model approved 2026-12-14; the answer FOLLOWS); a bounded stretch beside one reaching the edge | [GATE θ₁, point 19], [GATE θ₂, point 14] |  |
| 77 | `default-stretch-a-limit-ends` | new, `solve-default/` | "none found" naming the path-depth setting (or 80.5 mm) | [GATE θ₂, point 14] |  |
| 78 | `default-never-ranks-candidates-that-differ-in-an-integer` | new, `solve-default/` | `Rack` both not unique; `RackMin` 2 and 35 mm | [GATE θ₁, point 19] |  |
| 79 | `default-never-ranks-across-a-real-unknown-an-objective-leaves-tied` | new, `solve-default/` | `S2` both not unique | [GATE θ₁, point 19] |  |
| 80 | `several-tied-unknowns-are-not-built-yet-until-rooms` | new, `solve-default/` | `Holes`, `Corner`, `Rail`, `Sleeve`, `Lever`, `Pair`, `PlateW`: "not built yet" naming leaf μ₂ (FOLLOWS for `Pair` and `PlateW`); the rooms answers wait on `rooms-search` | [GATE θ₂, the rooms models], [GATE θ₂, point 20] |  |
| 81 | `free-auto-type-argument-and-placement-forms` | new, two files in `solve-default/` | `Bearing<auto(free): Seal>` and `at auto(free)` compile as today (only the value form is refused); the type argument resolves to `GasketSeal`; the compiler's warning is not pinned (nothing forwards it to the second output; task #10551); basis FOLLOWS |  | A1 |
| 82 | `two-roots-of-an-equality-are-not-unique` | new, `solve-default/` | `Unit` and `UnitBounded`: not unique, −1 and 1 (`UnitBounded` 1 by the superseded reading); `Steps`: `n` and `x` each not unique |  |  |

Vocabulary α₂ changes in the runner (the plan's 5.8, "A part's ranks", and decision D14): the `terms` cell (`own-objective`, `parameter-objective`, `default`, `pinned`) becomes `settled_by` (`pinned`, `objective` with its rank, `default` with its stretch); a part's `ranks`; the reasons "objectives conflict" and "objective undetermined"; a compile-warning row; a row for a source the second output refuses to parse (#60); the note kinds `container-objective-not-applied` and `robustness-floor-applied`, the warning `free-took-one`, the setting `cost_margin` and the word `cost-forms` go; `strict-bound` stays; the words `rooms-search`, `refused-forms`, `path-argument`, `claim`, `decided-below` and `tracked-sources` are added.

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
- Basis: RULED. The 7.5 mm is the default: the midpoint of the widest unbroken stretch of values that fit, 3 mm to 12 mm, (3 + 12) / 2 = 7.5 (objectives rulings, 3a, 2026-12-14, "By what fits (Recommended)", which showed "`t >= 3mm`, `t <= 12mm`, 7.5 mm"). The stress constraint is left out at every `t`, so it ends no stretch.
- Needs: counts, gap-origins, measure, reference, objective, solve-report, real-search, default-search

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
| Bracket.t | 7.5 mm (decided; settled by the default, stretch 3 mm to 12 mm); with the searches, within the tolerance the search states |
| Bracket/constraint[2] | undetermined (cause: `load` has no value) |
| Bracket/summary | violated 0, undetermined 1, failed 0 |
| Bracket, `check` | fails; with the partial flag, passes (undetermined only because a root parameter has no value) |
| BracketForced.t | 5 mm (decided); with the searches, within the tolerance the search states |
| BracketMin.t | 3 mm (decided); with the searches, within the tolerance the search states; `build` under the flag goes ahead with it |

- Under the option not picked: withhold. `t` has no value, with "`t` was not chosen: `load / (t * 20mm) <= 200MPa` cannot be evaluated because `load` has no value. Without it `t` would be 7.5 mm"; for the forced form "without it `t` would be 5 mm"; for the minimized form "without it `t` would be 3 mm" (sitting Q2 table).
- Candidates: partly. `BracketForced.t`: yes, 4mm, 5mm. `Bracket.t`: yes, by halving [GATE θ₁, point 19]: 2mm, 3mm, 7.5mm, 12mm, 13mm; the list meets the rule (2 mm and 13 mm do not fit, every listed value between does, and the verdict changes once between 2 mm and 3 mm and once between 12 mm and 13 mm). `BracketMin.t`: no: real-valued. Illustrative: 3mm, 7.5mm, 12mm.
- Existing entry: none.
- Parse: exit 0.

### conditional-constraint-left-out-where-undetermined

- Tests: a constraint that is violated at some candidates and undetermined at others for a cause the unknown cannot affect turns down the first and is left out at the second.
- From: addendum F1 table, last two rows; specification Part 5 point 1 (which names this entry).
- Rests on: `BracketElseFalse`: F1, dialog of 2026-12-09, Leo picked "Turned down (Recommended)": "An undetermined constraint turns the candidate down where the unknown can affect where the gap starts (the source relation of question 1); otherwise it is left out, as you ruled on question 2." Its value: objectives rulings, 3a, 2026-12-14, "By what fits (Recommended)": "The default is the midpoint of the widest unbroken stretch of values that fit. ... Three answers you were shown change: ... a 7.5 mm of 9 December becomes 8.5 mm." `BracketElseTrue`: PROPOSED, specification Part 5 point 1 ("A candidate under which a constraint is left out, against one that satisfies it"), listed with F1 as "Also shown as left to building: "whether a candidate that satisfies everything beats one under which a constraint is left out."" Its value: the same 3a.
- Basis: RULED (`BracketElseFalse`: the option of 3a names this change, from 7.5 mm to 8.5 mm; the turning down FOLLOWS from F1). PROPOSED (`BracketElseTrue`).
- Needs: counts, gap-origins, measure, reference, objective, solve-report, default-search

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
| BracketElseFalse.t | 8.5 mm (decided; settled by the default, stretch above 5 mm to 12 mm): candidates up to 5 mm are turned down (violated); above, the constraint is left out, and so is the stress constraint at every `t`; the values that fit are above 5 mm and up to 12 mm, one stretch, (5 + 12) / 2 = 8.5; a strict end gives the same midpoint as a closed one (default point 1); with the searches, within the tolerance the search states |
| BracketElseFalse/constraint[3] | undetermined |
| BracketElseTrue.t | PROPOSED 7.5 mm (decided; settled by the default, stretch 3 mm to 12 mm), as specification 2.1 is written (every `t` from 3 mm to 12 mm fits: satisfied up to 5 mm, left out above); with the searches, within the tolerance the search states. Preferring a candidate that satisfies everything (specification Part 5 point 1) would leave 3 mm to 5 mm, and the default would then give 5 mm by rooms measured against what fits (the reading specification 2.2, "Third", proposes) [GATE θ₁, point 17], or 4 mm by the middle of what is left |
| BracketElseTrue/constraint[3] | undetermined at 7.5 mm (satisfied at 5 mm or 4 mm under the other reading) |

- Under the option not picked: F1's option B gives the same on both rows (addendum F1 table). Under 3a's option not picked ("As written (slack)"): 7.5 mm on both rows, as the frozen version pinned.
- Candidates: yes, by halving [GATE θ₁, point 19]. `BracketElseFalse.t`: 4mm, 5mm, 8.5mm, 12mm, 13mm (4 mm and 5 mm are turned down by the `if` constraint, 13 mm by `t <= 12mm`; the verdict changes once between 5 mm and 8.5 mm, at 5 mm, and once between 12 mm and 13 mm). `BracketElseTrue.t`: 2mm, 3mm, 7.5mm, 12mm, 13mm. Both lists meet the rule. The stretch is of values that fit: a constraint left out ends nothing, and the `if` constraint ends the stretch of `BracketElseFalse` at 5 mm by its verdict, whatever its inner comparison.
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
- Needs: counts, measure, reference, objective, real-search, default-search (no objective is written: the 4 mm is the default's, a stretch of zero width, so the reference's finder, leaf ζ's, and the searches' default, leaf μ's, give it)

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
- Candidates: yes, by halving [GATE θ₁, point 19]. `RigN.m.shaft_d`: 3mm, 4mm, 5mm for each root. The values that fit are 4 mm alone (`shaft_d >= 4mm` and `shaft_d <= 4mm`), a stretch of zero width whose midpoint is 4 mm; 3 mm breaks the first bound, and 5 mm meets the flange and breaks the second. The frozen list, 5mm, 4mm, put the one fitting value at the low end of the list, where the reference's finder answers "none found"; the list as widened meets the rule (Last part C).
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

- Tests: a part's objective applies to its unknown when the `auto` is moved to the use site and the owner writes no objective, whether the unknown is written `auto` in place, named by a `let` first, or passed as an expression of it.
- From: sitting Q5 first model (`AsmA`); specification 2.2, "Second" (which names this entry); the plan's decision D11 item 5. `AsmB` is the plan session's: `AsmA` with the unknown named by a `let`. `AsmExpr` is the objectives rulings' smaller point 6, with the `Plate` of this entry. This entry was `part-objective-follows-unknown-moved-to-use-site` in the first catalogue seat's version; it takes the name the specification gives it.
- Rests on: `AsmA`: Q5, dialog of 2026-12-09: Leo picked "Yes: 5 mm (Recommended)". The option: "A part's objective follows an unknown moved to the use site, as its constraints do." Shown: "`Plate` with `t` from 3 mm to 9 mm and `minimize t`, used as `sub p : Plate { t = auto }` under `constraint self.p.t >= 5mm`: `t` = 5 mm". `AsmB` and `AsmExpr`: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)": "An objective inside the owner is used for every unknown of the owner that can affect it, by any route, exactly as a constraint inside counts." `Plate`'s line is inside the owner and `u` affects it through the argument, whether the argument is `u` or `u * 2`. Smaller point 6, 2026-12-15, "All six stand": "A part's objective follows an unknown passed as an expression: under `Plate`'s `minimize t`, `sub p : Plate { t = u * 2 }` uses it for `u`." Leo's rule of 2026-12-08: "let b = bar; foo(b) is equivalent to foo(bar)".
- Basis: RULED (`AsmA`). FOLLOWS (`AsmB`, `AsmExpr`: the statement was ruled, the values were not shown).
- Needs: measure, reference, objective, solve-report, real-search

```ri
structure def Plate   { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def AsmA    { sub p : Plate { t = auto }   constraint self.p.t >= 5mm }
structure def AsmB    { let u : Length = auto   sub p : Plate { t = u }   constraint self.p.t >= 5mm }
structure def AsmExpr { let u : Length = auto   sub p : Plate { t = u * 2 } }
```

| Path | Expect |
|---|---|
| AsmA.p.t | 5 mm (decided; settled by `Plate`'s `minimize t`, rank 0); with the searches, within the tolerance the search states |
| AsmA/constraint[0] | satisfied |
| AsmB.u | 5 mm (decided; settled by `Plate`'s `minimize t`, rank 0); with the searches, within the tolerance the search states |
| AsmB.p.t | 5 mm, as `AsmB.u` |
| AsmB/constraint[0] | satisfied |
| AsmExpr.u | 1.5 mm (decided; settled by `Plate`'s `minimize t`, rank 0): `t` = 2·`u`, `Plate`'s bounds give 3 ≤ 2·`u` ≤ 9, so `u` from 1.5 mm to 4.5 mm, and `minimize t` is least at 2 × 1.5 = 3; with the searches, within the tolerance the search states |
| AsmExpr.p.t | 3 mm |

- Under the option not picked: no: 7 mm, the middle of 5 to 9 (sitting Q5). Under 2a's "By direct reading only" (not picked): the same three answers, since `Plate`'s line reads `t`, which is `u` or `u * 2`, directly.
- Candidates: no: real-valued (`minimize t` at the bound). Illustrative: `AsmA/auto[p.t]` and `AsmB.u`: 3mm (breaks `>= 5mm`), 5mm, 7mm, 9mm; `AsmExpr.u`: 1mm (gives `t` = 2 mm, breaks `t >= 3mm`), 1.5mm, 3mm.
- Existing entry: related, `unknowns/definition-objective-on-use-site-auto-open` (constructor form, strict bound, no upper bound; pins only compilation; Last part A).
- Parse: `22-use-site-objective-through-a-let.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### part-objective-flat-in-a-taken-unknown-leaves-it-to-the-default

- Tests: a part's objective is used for an unknown its user took, through the part's own answer; where it is flat in that unknown and does not read it directly, the default chooses the unknown.
- From: sitting Q5, the paragraph on what must hold under "yes" whatever the exact rule; the objectives sheet, 2a and 2c ("the model shown on 9 December"). The sitting gives `len` "between 10 mm and 100 mm" without saying where; this source writes those bounds in `Asm`. Was `child-objective-on-own-unknown-does-not-steer-parent`: its test sentence ("does not also steer the parent") is reversed by 2a, and its answers stand.
- Rests on: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)": "An objective inside the owner is used for every unknown of the owner that can affect it, by any route, exactly as a constraint inside counts. ... It reverses, on models not shown to you then, the sentence of 9 December that a child's objective about its own unknown "does not also steer the parent"". Shown with it: "the model shown on 9 December, `k` = 0 and `len` = 55 mm". 2c, 2026-12-14, "Only what no objective reads (Recommended)": "The default chooses an unknown only where no objective the solve uses reads it directly." Shown with it: "the model of 9 December: `len` = 55 mm". 3a, 2026-12-14, "By what fits (Recommended)".
- Basis: RULED. `a`'s solve gives `k` = 0 at every `len` (`minimize k` over 0 to `len`). `Asm`'s solve uses `Beam`'s `minimize k` for `len` (2a), and it is 0 at every `len` from 10 mm to 100 mm: flat. It reads `k`, not `len`; `len` reaches it only through `a`'s solve, so it does not read `len` directly, and the default chooses `len`: (10 + 100) / 2 = 55 (seat catalogue-tracer, Part 2, #23).
- Needs: measure, reference, objective, solve-report, real-search, default-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k >= 0mm   constraint k <= len   minimize k }
structure def Asm  { sub a : Beam { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| Asm.a.k | 0 mm (decided, by `a`'s own solve, at every `len`); with the searches, within the tolerance the search states |
| Asm.a.len | 55 mm (decided; settled by the default, stretch 10 mm to 100 mm); with the searches, within the tolerance the search states |
| Asm, ranks of the part {`a.len`} | rank 0: `minimize k`, writer `Asm.a`, flat |

- Under the options not picked: 2a's "By direct reading only": the same (the objectives sheet, 2a table). 2c's "Everything left": 55 mm; "Nothing": under "like a constraint", `len` not unique, against the 55 mm shown (the objectives sheet, 2c table).
- Candidates: yes, by halving [GATE θ₁, point 19]. `Asm/auto[a.len]`: 5mm, 10mm, 55mm, 100mm, 105mm (5 mm and 105 mm break `Asm`'s bounds, every listed value between fits; the list meets the rule); `Asm.a.k`: 0mm, 5mm (a listed objective problem under each trial: `minimize k` takes 0 mm).
- Existing entry: none.
- Parse: exit 0.

### user-objective-ranks-before-the-used-parts-own

- Tests: an objective written by the user of a part comes before the part's own, and the part's chooses only among what the user's leaves equally good.
- From: sitting Q6 (the model with `maximize y`); the objectives sheet, 2b, models 4 and 6. Was `objectives-from-two-places-on-one-solve-refused`; the refusal is gone, and model 6 (`Asm6`) is added.
- Rests on: objectives rulings, 2b, 2026-12-13, "User before used (Recommended)": "An objective written by the user of a part comes before the part's own; an objective in a sub's braces counts as its writer's. Each chooses only among what the earlier ones leave equally good." Shown with it: "`Beam` with `minimize len` under `Asm` with `maximize y`, `y <= self.a.len`: `y` = `len` = 100 mm; the same with `y <= 50mm`: `y` = 50 mm, then `len` = 50 mm". Both objectives are used for the part {`a.len`, `y`}, tied by `y <= self.a.len` (2a). The result records them in order (smaller point 3).
- Basis: RULED (both roots).
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def Beam { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def Asm  { sub a : Beam { len = auto }   let y : Length = auto
                     constraint y >= 0mm   constraint y <= self.a.len   maximize y }
structure def Asm6 { sub a : Beam { len = auto }   let y : Length = auto
                     constraint y >= 0mm   constraint y <= self.a.len   constraint y <= 50mm   maximize y }
```

| Path | Expect |
|---|---|
| Asm.y | 100 mm (decided; settled by `maximize y`, rank 0): the largest `y` with `y` ≤ `len` ≤ 100 mm is 100 mm, reached only at `len` = 100 mm; with the searches, within the tolerance the search states |
| Asm.a.len | 100 mm (decided; settled by `maximize y`, rank 0); with the searches, within the tolerance the search states |
| Asm, ranks of the part {`a.len`, `y`} | rank 0: `maximize y`, writer `Asm`, narrowed; rank 1: `minimize len`, writer `Asm.a`, not reached |
| Asm6.y | 50 mm (decided; settled by `maximize y`, rank 0): `y` ≤ min(`len`, 50 mm), so the largest `y` is 50 mm, for every `len` from 50 mm to 100 mm; with the searches, within the tolerance the search states |
| Asm6.a.len | 50 mm (decided; settled by `minimize len`, rank 1): least `len` among 50 mm to 100 mm; with the searches, within the tolerance the search states |
| Asm6, ranks of the part {`a.len`, `y`} | rank 0: `maximize y`, writer `Asm6`, narrowed; rank 1: `minimize len`, writer `Asm6.a`, narrowed |

- Under the options not picked (2b): "Used before user": `len` = 10 mm, `y` = 10 mm on both roots. "Refused": an error. "Added": `minimize len - y`, zero wherever `y` = `len`: not unique (the objectives sheet, 2b table). The frozen version pinned the failure "not built yet", by the interim rule of 2026-12-09, which Leo's pick replaced.
- Under the option not picked on "equally good" (the amendment rulings, 2026-12-15, picked "Exact (Recommended)"; not picked, "Within a tolerance of the value", 1 µm of the objective's value): `Asm6` gives 49.999 mm and 49.999 mm, within the tolerance the search states of the answer above (seat design-order, section 3), so the rows hold under either reading.
- Candidates: no: real-valued (objectives at bounds). Illustrative: `Asm/auto[a.len]`: 10mm, 50mm, 100mm; `Asm.y`: 0mm, 50mm, 100mm; the same lists for `Asm6`, where (50 mm, 50 mm) and (100 mm, 50 mm) are best at rank 0 and `minimize len` takes the first.
- Existing entry: none.
- Parse: `24-user-objective-ranks-before-the-used-parts-own.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### default-settles-an-unknown-no-objective-reads

- Tests: where the one objective a part uses chooses one of its unknowns and leaves another, tied to it by a constraint, with several equally good values, and no objective reads the second, the first is decided by the objective and the second by the default.
- From: sitting Q6 "Model 6" (the same without `maximize y`); the objectives sheet, 2c, model 5. Was `use-site-objective-leaves-other-unknown-tied`.
- Rests on: for `a.len`: "Several equally good candidates, where one unknown has the same value in all of them", dialog of 2026-12-13: Leo picked "Yes: wall is 2 mm". The option: "Judged unknown by unknown: an unknown with the same value in every equally good candidate is decided, and the others are not unique, with two candidates shown." With 2a, 2026-12-13, "Like a constraint (Recommended)": `Beam`'s `minimize len` is used for `a.len`. For `y`: 2c, 2026-12-14, "Only what no objective reads (Recommended)": "The default chooses an unknown only where no objective the solve uses reads it directly. ... A library part's objective never takes the default from an unknown it does not mention". Shown with it: "`Beam` with `minimize len` and an `Asm` whose `y` no objective reads: `len` = 10 mm and `y` = 5 mm". 3a, 2026-12-14, "By what fits (Recommended)".
- Basis: RULED (both rows). `minimize len` gives `len` = 10 mm in every best candidate; the best are (10 mm, `y`) for every `y` from 0 mm to 10 mm. No used objective reads `y`, so the default chooses it with `len` held at 10 mm: the stretch is 0 mm to 10 mm, (0 + 10) / 2 = 5 (seat catalogue-tracer, Part 2, #25).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def Beam { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def Asm  { sub a : Beam { len = auto }   let y : Length = auto
                     constraint y >= 0mm   constraint y <= self.a.len }
```

| Path | Expect |
|---|---|
| Asm.a.len | 10 mm (decided; settled by `minimize len`, rank 0): it is 10 mm in every best candidate; with the searches, within the tolerance the search states |
| Asm.y | 5 mm (decided; settled by the default, stretch 0 mm to 10 mm, with `a.len` held at 10 mm); with the searches, within the tolerance the search states |
| Asm, ranks of the part {`a.len`, `y`} | rank 0: `minimize len`, writer `Asm.a`, narrowed |

- Under the options not picked: "No: wall has no value" (2026-12-13; unknowns chosen together are answered together): `a.len` no value too, the part not unique. 2c's "Everything left": 10 mm and 5 mm; "Nothing": `y` not unique (the objectives sheet, 2c table).
- Candidates: partly. `Asm/auto[a.len]`: no: real-valued (`minimize len` at a bound); illustrative 10mm, 20mm. `Asm.y`: yes, by halving [GATE θ₁, point 19]: −1mm, 0mm, 5mm, 10mm, 21mm. With `len` held at 10 mm, −1 mm and 21 mm do not fit and every listed value between does; the verdict changes once between −1 mm and 0 mm and once between 10 mm and 21 mm. The list meets the rule. The written bound `y >= 0mm` ends the stretch though it lies below the range setting's lower edge for a length (1 µm): the range setting is where a search looks, never an end (specification 2.2, "Third").
- Existing entry: none.
- Parse: exit 0.

### container-claims-a-child-unknown-at-the-use-site

- Tests: an unknown a container writes `auto` for in a sub's braces, or passes down through a parameter of the definition in between, is the container's, and the container's objective chooses it.
- From: sitting Q4 (`Rivet`, `Panel`); addendum O (`Leaf`, `Mid`, `Top`, and the route through `Mid`). `PanelAtUse` is sitting Q4's "write `sub r : Rivet { n = auto }`"; `MidPass`/`TopPass` are addendum O's second `Mid`/`Top`. Was `container-objective-cannot-choose-child-own-unknown`. Its roots `Panel` and `Top`, which wrote no claim and were refused by an interim rule, are now compile errors and moved to `objective-that-can-choose-nothing-is-a-compile-error` (Part 8), a file each; the rows `Panel/solves`, `Panel/summary`, `Panel.r.n`, `Top/solves`, `Top/summary` and `Top.m.leaf.t` went with them.
- Rests on: objectives rulings, question 1, 2026-12-13, "Claim by path (Recommended)": "A container takes a decision at any depth by writing `auto` for it by path ... The unknown is then the container's, so its constraints count and its objective chooses." At one level this is the rule of 2026-11-25 ("Each written `auto` is one decision, made where it is written"), in today's syntax. `TopPass` passes the decision through a parameter of `MidPass`, which `TopPass` gives `auto`.
- Basis: FOLLOWS (both roots).
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def Rivet { param n : Real = auto   constraint n >= 10   constraint n <= 100   pub let cost = 0.5 * n }
structure def PanelAtUse { sub r : Rivet { n = auto }   minimize self.r.cost }

structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def MidPass { param leaf_t : Length = auto   sub leaf : Leaf { t = leaf_t } }
structure def TopPass { sub m : MidPass { leaf_t = auto }   minimize self.m.leaf.mass }
```

| Path | Expect |
|---|---|
| PanelAtUse.r.n | 10 (decided; settled by `minimize self.r.cost`, rank 0): the objective is 0.5·`n`, least at `n` = 10; with the searches, within the tolerance the search states |
| TopPass.m.leaf.t | 3 mm (decided; settled by `minimize self.m.leaf.mass`, rank 0): `t` = `leaf_t`, `Leaf`'s bounds count (inside the owner), 2·`t` least at 3 mm; with the searches, within the tolerance the search states |

- Under the options not picked (question 1): "Handed down (inheritance)" and "Taken by reading": the same answers. "Never deeper than one level": the same (both roots claim at one level or pass a parameter).
- Candidates: no: real-valued (`minimize` at a bound). Illustrative: `PanelAtUse/auto[r.n]`: 10, 55, 100; `TopPass/auto[m.leaf_t]`: 3mm, 6mm, 9mm.
- Existing entry: none (`guards-and-presence/guard-reads-own-solved-unknown` has an unrelated `Panel`).
- Parse: `26-container-claims-a-child-unknown-at-the-use-site.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### container-objective-does-not-reach-child-unknown

- Tests: a container's objective that reads no unknown of a child's own definition does not reach the child: nothing is inherited, the child decides its own unknown by its own terms or the default, and no note or report is given, since nothing was meant to apply.
- From: the plan's decision D8 (its model); the objectives sheet, question 1, model 3 (`examples/objective_inheritance.ri` with a plain `auto`); specification 2.2, "Second" (which names this entry).
- Rests on: objectives rulings, question 1, 2026-12-13, "Claim by path (Recommended)": "Nothing is inherited, nothing is taken by reading. ... Spec 10.5 inheritance and the merged whole-model problem go." Shown in its table, model 3: "`k` = 5 mm (its own default); `w` = 1 mm. No note is needed: `P`'s objective does not read `k`". He was told that the interim note of the third dialog of 2026-12-13 goes with it. `auto(free)` is not accepted for a value (objectives rulings, question 4, "Change to: remove it"), so the source writes a plain `auto`; `k` has one best value, so the answer is the same.
- Basis: RULED (as shown: `w` 1 mm; `c.k` 5 mm). FOLLOWS (no note: the sheet's table said "No note is needed", and the note goes with the interim rule that gave it; no option Leo picked showed this model without its note).
- Needs: measure, reference, objective, solve-report, real-search, default-search

```ri
structure def C { param k : Length = auto   constraint k >= 2mm   constraint k <= 8mm }
structure def P { param w : Length = auto   constraint w >= 1mm   constraint w <= 9mm   minimize w   sub c : C {} }
```

| Path | Expect |
|---|---|
| P.w | 1 mm (decided; settled by `minimize w`, rank 0); with the searches, within the tolerance the search states |
| P.c.k | 5 mm (decided; settled by the default, stretch 2 mm to 8 mm, (2 + 8) / 2 = 5; no note); with the searches, within the tolerance the search states |
| P, ranks of the part {`w`} | rank 0: `minimize w`, writer `P`, narrowed |
| P.c, ranks of the part {`k`} | none |
| P/solves, P.c/solves | no failure |
| (file) | no compile error and no compile warning: `minimize w` reads only `P`'s own `w` |

- Under the options not picked: the third dialog of 2026-12-13, "The default, with a note", the frozen version's answer under the interim rule: the same values, and `c.k`'s decision carries a note naming `P`'s `minimize w` and task #11678. Question 1's "Handed down (inheritance)": by inheritance `k` is under `minimize w`, which is flat in `k`: 5 mm or not unique (the objectives sheet, question 1 table).
- Candidates: partly. `P.w`: no: real-valued (`minimize` at a bound); illustrative 1mm, 5mm, 9mm. `P.c.k`: yes, by halving [GATE θ₁, point 19]: 1mm, 2mm, 5mm, 8mm, 9mm; the list meets the rule.
- Existing entry: none. Related tracked sources that lose their subject under question 1 (the plan's 5.7; the objectives sheet, "What each costs"): `examples/objective_inheritance.ri`, `crates/reify-cli/tests/fixtures/explain_inherited.ri`, `tests/prd-gate/fixtures/objective_inherit_ambiguous.ri`.
- Parse: `27-container-objective-does-not-reach-child-unknown.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### plain-auto-with-equal-best-values-not-unique

- Tests: a plain `auto` with several equally good values has no value, and two of them are shown.
- From: sitting Q7; design draft, table row "`n : Int = auto` from 1 to 4"; rulings, "By building the reference" (shown: "not unique for an integer from 1 to 4"); specification 2.3, "Not unique"; the objectives sheet, 2c, model 9 (`S11`, the bound moved to 11).
- Rests on: Q7, dialog of 2026-12-09: Leo picked "Fail (Recommended, held loosely)". The option: "A plain `auto` with two equally good values has no value, and the report shows two of them." Shown: "`minimize (x - 2) * (x - 2) * (x - 8) * (x - 8)` over 0 to 10, no value, 2 and 8 shown; `n : Int = auto` from 1 to 4, no value". `S11`: objectives rulings, 2c, 2026-12-14, "Only what no objective reads (Recommended)": "Where an objective reads an unknown and leaves it tied, the unknown is not unique and two values are shown." Shown with it, model 9: "two equal minima at 2 and 8 with bounds 0 to 11: not unique, 2 and 8 shown". `N` also rests on default point 3, 2026-12-14, "All four stand": the default never ranks candidates that differ in an integer unknown.
- Basis: RULED (all three roots). `S` and `S11`: the objective reads `x` directly and leaves it tied at 2 and 8, so the default takes no part (2c), whatever the bounds. `N`: an integer, no objective, and the default chooses only real-valued unknowns. Each root has one unknown, so the ruling on judging unknown by unknown does not change it.
- Needs: measure, reference, objective, solve-report, discrete-search, real-search, default-search (the verdict over real numbers that `x` has two best values)

```ri
structure def S   { param x : Real = auto   constraint x >= 0   constraint x <= 10
                    minimize (x - 2) * (x - 2) * (x - 8) * (x - 8) }
structure def S11 { param x : Real = auto   constraint x >= 0   constraint x <= 11
                    minimize (x - 2) * (x - 2) * (x - 8) * (x - 8) }
structure def N   { param n : Int = auto   constraint n >= 1   constraint n <= 4 }
```

| Path | Expect |
|---|---|
| S.x | no value: not unique; 2 and 8 shown (with the searches, each within the tolerance the search states) |
| S11.x | no value: not unique; 2 and 8 shown (with the searches, each within the tolerance the search states): the objective is a product of squares, 0 at 2 and at 8 and above 0 elsewhere |
| N.n | no value: not unique; two of 1, 2, 3, 4 shown |

- Under the options not picked: Q7's tie-break (say, the smallest): `x` = 2, `n` = 1 (sitting Q7). 2c's "Everything left": `S11.x` = 8, since rooms at 2 are 2 and 9 and at 8 are 8 and 3, least 2 against 3; `S.x` still not unique, the bounds 0 and 10 being symmetric about 5 (the objectives sheet, 2c table).
- Candidates: yes. `S.x`, `S11.x`: 2, 5, 8 (2 and 8 both give 0, the least a product of squares can be, visible in the source; 5 gives 81). `N.n`: 1, 2, 3, 4.
- Existing entry: none.
- Parse: `28-plain-auto-with-equal-best-values-not-unique.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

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

### free-auto-on-a-value-is-a-compile-error

- Tests: `auto(free)` written for a value is a compile error of the second output; written plain, the same unknown with several equally good values is not unique.
- From: sitting Q7 (the option's second sentence); the objectives sheet, question 4, its table row 1. The source is the plan session's: `N` of `plain-auto-with-equal-best-values-not-unique` with `auto(free)`. Was `free-auto-takes-one-and-says-so`: `auto(free)` no longer takes one, and the warning that said so is gone. The type-argument and placement forms of `auto(free)` stay as they are (ruled 2026-12-15, "Keep both as they are"): `free-auto-type-argument-and-placement-forms` (Part 9).
- Rests on: objectives rulings, question 4, 2026-12-14 and 2026-12-15, "Change to: remove it": "`auto(free)` is no longer accepted for a value; every `auto` is plain, and a tie is reported with two candidates until the writer adds a constraint or an objective." Shown: "`n` from 1 to 4, plain: not unique". And on 2026-12-15: "If the lack of auto(free) proves to be too frustrating then we can add it back later". This overtakes "`auto(free)` takes one and says so" of 2026-12-09. Where the error is raised: the plan's decision D14: by the second output, with a code of its own; the old compiler is not changed before the switch.
- Basis: RULED (`PinsPlain` not unique, as shown). FOLLOWS (the error on `Pins`: the option says `auto(free)` "is no longer accepted for a value", and no model written `auto(free)` was shown with that answer). The error's code is leaf ψ₁'s to name.
- Files: two. `Pins` alone, which must not compile; `PinsPlain` alone, which compiles.
- Needs: `Pins`: refused-forms. `PinsPlain`: reference, solve-report, discrete-search

```ri
// file free-auto-on-a-value-is-a-compile-error
structure def Pins { param n : Int = auto(free)   constraint n >= 1   constraint n <= 4 }

// file free-auto-on-a-value-is-a-compile-error-plain
structure def PinsPlain { param n : Int = auto   constraint n >= 1   constraint n <= 4 }
```

| Path | Expect |
|---|---|
| (file `Pins`) | compile error of the second output: `auto(free)` is not accepted for a value; it names `param n : Int = auto(free)` and says to write `auto` and a constraint or an objective that leaves one value |
| PinsPlain.n | no value: not unique; two of 1, 2, 3, 4 shown |
| PinsPlain/constraint[0], PinsPlain/constraint[1] | undetermined (they read `n`) |

- Under the options not picked (question 4, the objectives sheet's table, row 1): "Stands: solver's choice": decided, one of 1 to 4, with the note "free: other values may be equally good" (the frozen version pinned the same, with the warning `free-took-one`). "Change to: fixed by the design": 1, with a warning.
- Candidates: partly. `Pins`: no: other reason (a compile error). `PinsPlain`: yes, 1, 2, 3, 4.
- Existing entry: none.
- Parse: `30-free-auto-on-a-value-is-a-compile-error.ri` exit 0; `30-free-auto-on-a-value-is-a-compile-error-plain.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-term-links-only-what-it-reads

- Tests: a term of an objective that is a sum ties only the unknowns that can affect it, so an unknown with no value that fits does not take the other's value away; naming the sum with a `let`, or writing two `minimize` lines, gives the same; an objective that is not a sum ties every unknown it reads.
- From: sitting Part 3 smaller point 1 (Leo's question, 2026-12-10: "wouldn't it be more uniform to say that minimize x plus y with no feasible value for x just minimizes y?"); rulings, 2026-12-13, "An objective that is a sum, where one of its unknowns has no value that fits" (the model `Frame` and its three variants); specification 2.6 and 2.2, "Second".
- Rests on: the dialog of 2026-12-13: Leo picked "Yes: post is 2 mm (Recommended)". The option: "A sum is taken term by term: a term ties together only the unknowns that can affect it. `rail` has no value, with its two constraints named; `post` is minimised on its own. Naming the sum with a `let` first gives the same, and so do two `minimize` lines, which the language specification adds together. An objective that is not a sum cannot be divided; it goes to the objectives design (task #11678), and until that rules both unknowns have no value there." Shown on `Frame`: "`rail` no value, nothing fits, `rail >= 5mm` and `rail <= 3mm` named; `post` 2 mm. The same answers for `let total = rail + post   minimize total` and for the two lines `minimize rail`, `minimize post`. For `minimize rail * post`: "rail, post: no value, until the objectives design rules"".
  `FrameProd`: objectives rulings, smaller point 5, 2026-12-15, "All six stand": "**A product ties its unknowns.** With `minimize rail * post`, if `rail` has no value that fits then neither has `post`. This is what you were shown on 13 December "until the objectives design rules"; proposed to stay." `FrameScaled`: smaller point 1, the same dialog: "**A constant factor is distributed over a sum.** `minimize 2 * (rail + post)` is taken term by term, like `minimize 2 * rail + 2 * post`. "Constant" means no unknown of the owner can affect it."
- Basis: RULED (values and what is named, the first four roots; `FrameProd` now by smaller point 5, no longer interim). FOLLOWS (`FrameScaled`'s values, from smaller point 1 and the `Frame` answer: the terms are 2·`rail` and 2·`post`, untied, so `rail` has no value that fits and `post` is least at 2 mm, seat catalogue-tracer, Part 3, N17; the verdicts, from F3, 2026-12-09).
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
structure def FrameScaled {
    param rail : Length = auto
    param post : Length = auto
    constraint rail >= 5mm
    constraint rail <= 3mm
    constraint post >= 2mm
    constraint post <= 10mm
    minimize 2 * (rail + post)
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
| FrameProd.rail | value undefined (no value fits) |
| FrameProd.post | value undefined (no value fits: one part with `rail`, tied by the product, which is one term) |
| FrameProd/constraint[0], [1], [2], [3] | undetermined |
| FrameScaled.rail | value undefined (no value fits: `rail >= 5mm` and `rail <= 3mm` named) |
| FrameScaled.post | 2 mm (decided; settled by the term `2 * post` of `minimize 2 * (rail + post)`, rank 0); with the searches, within the tolerance the search states |

- Under the options not picked: "No: post has no value" ("an objective ties every unknown it reads into one problem"): `post` no value in all five roots; "The middle: post is 6 mm" ("an objective that cannot be evaluated is left out, and the default applies"). Without smaller point 1, `FrameScaled`'s objective would be one term, and `post` would have no value as in `FrameProd`.
- Candidates: partly. `FrameProd`: yes, `rail`: 2mm, 4mm, 6mm; `post`: 2mm, 6mm, 10mm (every candidate is turned down by `rail`'s contradiction, visible in the source). `Frame`, `FrameLet`, `FrameTwo`, `FrameScaled`: `rail` yes on the same list; `post` no: real-valued (`minimize` at a bound), illustrative 2mm, 6mm, 10mm.
- Existing entry: none. This entry replaces the models seat's `SumObj` and `ProdObj`, which had the same shape with other names and were not shown to Leo.
- Parse: `31-objective-term-links-only-what-it-reads.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-leaves-a-part-untouched

- Tests: in a definition whose objective no term of which one part's unknowns can affect, that part is compared by the default, while the part the objective reaches is compared by it.
- From: specification 2.2, "Second" (which names this entry). The source is the plan session's.
- Rests on: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)": "An objective inside the owner is used for every unknown of the owner that can affect it" (`w` cannot affect `minimize t`, so it is not used for `w`); 2c, 2026-12-14, "Only what no objective reads (Recommended)": "The default chooses an unknown only where no objective the solve uses reads it directly"; 3a, 2026-12-14, "By what fits (Recommended)". The split into two parts follows from 2026-12-13, "Yes: post is 2 mm (Recommended)" ("a term ties together only the unknowns that can affect it").
- Basis: FOLLOWS (both rows; `w` is no longer PROPOSED: 2c settles it). `t`: `minimize t` over 3 mm to 12 mm, 3 mm. `w`: the stretch 1 mm to 5 mm, (1 + 5) / 2 = 3 (seat catalogue-tracer, Part 2, #32).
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
| S.t | 3 mm (decided; settled by `minimize t`, rank 0); with the searches, within the tolerance the search states |
| S.w | 3 mm (decided; settled by the default, stretch 1 mm to 5 mm); with the searches, within the tolerance the search states |
| S, ranks of the part {`t`} | rank 0: `minimize t`, writer `S`, narrowed |
| S, ranks of the part {`w`} | none |

- Under the other reading (the owner's objective is used for every part of the owner, whatever it reads, which 2a's "that can affect it" excludes): `w` would be compared by `minimize t`, which every `w` from 1 mm to 5 mm leaves equal; even then 2c gives 3 mm, since `minimize t` does not read `w`. Under 2c's "Nothing" (not picked): `w` not unique.
- Candidates: partly. `S.t`: no: real-valued (`minimize` at a bound); illustrative 3mm, 7.5mm, 12mm. `S.w`: yes, by halving [GATE θ₁, point 19]: 0mm, 1mm, 3mm, 5mm, 6mm; the list meets the rule.
- Existing entry: none.
- Parse: exit 0 (source unchanged).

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
- The dropped root. The first catalogue seat's `OneSided { param t : Length = auto   constraint t >= 5mm }`, an unknown bounded on one side with no objective, is a compile error today, so it is not carried here: `crates/reify-compiler/src/compile_builder/post_passes/one_sided_auto.rs` (task #6692) refuses a strict `auto` that its template's own constraints provably bound on one side only, with code `ConstraintNonUnique` and "no constraint bounds `OneSided.t` above" (the language specification's 9.3). That pass abstains on a template that writes an objective, which is why `AutoMinimize` compiles. The default's own case, a stretch that ends only at the edge of the range setting, is ruled ("none found", naming the missing bound: default point 4, 2026-12-14); the entry `default-stretch-reaching-the-range-edge-is-none-found` (Part 9) carries a one-sided `auto` that the compiler cannot prove (`2 * t >= 10mm`), as Leo approved on 2026-12-14 (escalation esc-11874-3). Whether the compile error for one it can prove stays on the new engine is not ruled: gate θ₂ (#11858) brings it.
- Candidates: no: real-valued. None listed for either root: a listed run of `AutoMinimize` would decide its least listed value, which is the listed problem's answer. The entry runs with the searches only.
- Existing entry: none.
- Parse: exit 0.

### objective-undetermined-under-fitting-trial

- Tests: an objective that cannot be evaluated under any fitting candidate, for a cause no unknown can affect, is not left out: the unknowns it would choose have no value, with the reason "objective undetermined" naming the term and its cause.
- From: specification Part 5 point 4 ("`minimize t * load` with `load` missing"); the objectives rulings' smaller point 2, which takes this model as its example. Source is the models seat's, on the `Bracket` of Q2. The narrowing to the unknowns still open when the objective's rank comes, and an unknown it does not read, are in `objective-undetermined-takes-only-what-is-still-open` (Part 7).
- Rests on: objectives rulings, smaller point 2, 2026-12-15, "All six stand": "**An objective that cannot be evaluated**, under a candidate that fits, for a cause no unknown can affect (`minimize t * load` with `load` missing): the unknowns it reads have no value, with that reason. It is not left out, because the value the rest would give is best for no value of `load`. Today the solve plan answers "not built yet" here." The amendment rulings, 2026-12-15, "Only a real conflict (Recommended)", narrow it: the objective "takes a value only from an unknown still open when its turn comes"; here it is the only rank, so `t` is open and the answer is unchanged (specification 2.2, "A rank that cannot compare"). The form, a reason on the unknown and never a failure of the solve: the plan's decision D16 and 5.8 (the reason's name and what it carries; seat design-order, section 6(b)).
- Basis: RULED (no value, with that reason). PROPOSED (the reason's name, "objective undetermined", and what it carries).
- Needs: gap-origins, measure, reference, objective, solve-report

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
| Bracket.t | value undefined (objective undetermined: the term `t * load` of `minimize t * load`, rank 0, cannot be evaluated; cause `load`, which has no value). Every `t` from 3 mm to 12 mm fits (specification 2.1: no constraint reads `load`), and the objective is undefined under every trial |
| Bracket/constraint[0], Bracket/constraint[1] | undetermined (they read `t`) |
| Bracket, ranks of the part {`t`} | rank 0: `minimize t * load`, writer `Bracket`, undetermined |
| Bracket, `check` | fails (the reason is of the class "other", the plan's 5.8) |

- Under the options not picked: the frozen version's answer, by specification Part 5 point 4 as it then stood: the failure "not built yet". Left out, as the point says it is not: the default would give 7.5 mm, the midpoint of 3 mm to 12 mm.
- Candidates: yes. `Bracket.t`: 3mm, 7.5mm, 12mm. Every listed candidate fits and the objective is undefined under each, for a cause visible in the source (`load` is a root parameter with no value).
- Existing entry: none.
- Parse: exit 0 (source unchanged).

### equality-met-as-closely-as-possible

- Tests: among fitting candidates, one that brings the two sides of an `==` closer is better, before any objective; the tolerance stays what `check` accepts.
- From: rulings, third dialog of 2026-12-12 ("The rule for `==` when a solve chooses"); specification 2.2, "First".
- Rests on: Leo picked "As close as possible (Recommended)". The option: "Among fitting candidates, one that brings the two sides of an `==` closer together is better, before any objective." Shown: "`x == 20mm` alone, where every `x` from 19.999 mm to 20.001 mm satisfies the constraint, gives 20 mm; with `constraint x >= 20.0005mm` added, 20.0005 mm, and `check` reports both satisfied."
- Basis: RULED. Checked in the tree: `==` on lengths accepts a difference up to 1 micrometre (`crates/reify-core/src/scalar_tolerance.rs::scalars_equal`, `LENGTH_FLOOR_M`), and "Ordering comparisons are NOT toleranced" (that module's header; `crates/reify-expr/src/lib.rs::eval_cmp`), which is what makes 20.0005 mm the answer.
- Needs: measure, reference, solve-report, real-search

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

- Tests: under nesting the child decides its own unknown by its own default given the argument, and the parent's answer follows from that rule; merging the two owners' unknowns gives other answers; the parent's default depends only on which of its values fit, whatever the child's own bounds.
- From: sitting Q8 model H and "H with `>= 10mm`"; design draft, table row "Beam H"; specification 2.4; rulings, "By building the reference" (shown: "60 mm and 30 mm"). `AsmMid` and `AsmTenth` are the objectives sheet's nesting rows of question 3a ("`len` above a `Beam` with its own `k`, 10 to 100 mm: 55 mm whatever the beam's own bounds").
- Rests on: Q8, first dialog of 2026-12-12, "Nesting is the meaning (Recommended)". Shown: "beam H, 60 mm and 30 mm nested against 65 mm and 30 mm merged; beam H with `>= 10mm`, 73.3 mm and 36.7 mm nested against 70 mm and 40 mm merged; "The answer is the nested one on all three."" Objectives rulings, 3a, 2026-12-14, "By what fits (Recommended)": "The default is the midpoint of the widest unbroken stretch of values that fit. ... Three answers you were shown change: 73.3 mm and 36.7 mm become 60 mm and 30 mm". Shown with it: "`len` above a `Beam` with its own `k`, 10 to 100 mm, 55 mm whatever the beam's own bounds".
- Basis: RULED (`AsmH`, `AsmH10`, and `len` of `AsmMid` and `AsmTenth`, as shown). FOLLOWS (`AsmMid.a.k` and `AsmTenth.a.k`: not shown; each is the child's default given `len`). The child, given `len`, fits `k` from 0 to `len` and takes the midpoint, `len` / 2. `AsmH`: `a.k == 30mm` is met first, so `len` / 2 = 30, `len` = 60 mm. `AsmH10`: `a.k >= 10mm` means `len` / 2 ≥ 10, `len` ≥ 20 mm; with `len` ≤ 100 mm the values that fit are 20 mm to 100 mm, one stretch; (20 + 100) / 2 = 60, `k` = 30. The child's own `k <= len` does not move the parent: only the fit verdict counts. `AsmMid`: the child fits at every `len` ≥ 0, so `len` fits 10 mm to 100 mm: 55 mm, `k` = 27.5 mm. `AsmTenth`: the same `len`, 55 mm; the child's `k` fits 0 to 5.5 mm, 2.75 mm (seat catalogue-tracer, Part 2, #39, and Part 3, N10).
- Needs: measure, reference, objective, solve-report, real-search, default-search

```ri
structure def Beam { param len : Length   param k : Length = auto   constraint k >= 0mm   constraint k <= len }
structure def AsmH { sub a : Beam { len = auto }   constraint self.a.k == 30mm   constraint self.a.len <= 100mm }
structure def AsmH10 { sub a : Beam { len = auto }   constraint self.a.k >= 10mm   constraint self.a.len <= 100mm }
structure def AsmMid { sub a : Beam { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
structure def BeamTenth { param len : Length   param k : Length = auto   constraint k >= 0mm   constraint k <= len / 10 }
structure def AsmTenth { sub a : BeamTenth { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| AsmH.a.len | 60 mm (decided; settled: pinned, the `==` leaves one value); with the searches, within the tolerance the search states |
| AsmH.a.k | 30 mm (decided, by `a`'s own solve; settled by the default, stretch 0 mm to 60 mm); with the searches, within the tolerance the search states |
| AsmH10.a.len | 60 mm (decided; settled by the default, stretch 20 mm to 100 mm); with the searches, within the tolerance the search states |
| AsmH10.a.k | 30 mm (decided, by `a`'s own solve; settled by the default, stretch 0 mm to 60 mm); with the searches, within the tolerance the search states |
| AsmMid.a.len | 55 mm (decided; settled by the default, stretch 10 mm to 100 mm); with the searches, within the tolerance the search states |
| AsmMid.a.k | 27.5 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |
| AsmTenth.a.len | 55 mm (decided; settled by the default, stretch 10 mm to 100 mm); with the searches, within the tolerance the search states |
| AsmTenth.a.k | 2.75 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |

- Under the options not picked: Q8's merge, into one solve at the parent: `AsmH` 65 mm and 30 mm; `AsmH10` 70 mm and 40 mm (sitting Q8 table). 3a's "As written (slack)", the frozen version's rule: `AsmH10` 73.3 mm (220/3) and 36.7 mm; `AsmMid` 66.7 mm and `AsmTenth` 95.2 mm; for `AsmH10` the child's slack `len` / 2 − 10 equals the parent's 100 − `len`, so `len` = 220/3 = 73.3 mm and `k` = `len` / 2 = 110/3 = 36.7 mm (the seat gives the other two figures without working) (seat catalogue-tracer, Part 3, N10).
- Candidates: partly. `AsmH`: no: real-valued for the parent's list (the child's `k` is a midpoint found by halving). Illustrative: `AsmH/auto[a.len]`: 20mm, 60mm, 120mm (the `==` is met exactly at 60 mm, which is listed). The child's list must still bracket the child's stretch, 0 to `len`, under each outer value listed, or the child answers "none found" and the outer trial shows nothing (specification Part 3, C4): `AsmH.a.k`: −10mm, 0mm, 30mm, 60mm, 130mm (the frozen list, 10mm, 30mm, 60mm, has its lowest value fitting under every outer value; Last part C). `AsmH10`, `AsmMid`, `AsmTenth`: yes, by halving [GATE θ₁, point 19], with the child's list wide enough to bracket the child's stretch under every outer value tried: `AsmH10/auto[a.len]`: 0mm, 10mm, 20mm, 60mm, 100mm, 120mm, and `AsmH10.a.k`: −10mm, 0mm, 130mm (under each outer value `v` the child halves to the ends 0 and `v`; the outer verdict changes once between 10 mm and 20 mm, at 20 mm, and once between 100 mm and 120 mm); `AsmMid/auto[a.len]` and `AsmTenth/auto[a.len]`: 5mm, 10mm, 55mm, 100mm, 105mm, with the same child lists. The lists meet the rule (seat design-default, section 2 traces the cost on `AsmH10`).
- Existing entry: same, `unknowns/child-default-objective-shapes-parent-answer` (`AsmH`, same source as `Asm`, pinned 60 mm and 30 mm; Last part B). `AsmH10`, `AsmMid`, `AsmTenth`: none; `AsmMid` is close to `unknowns/auto-owned-by-writer-sub-and-value-alike` (55 mm; Last part B).
- Parse: `39-nested-child-middle-shapes-parent-answer.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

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
- Rests on: specification 1 ("Link" and "Part"; ruled for the split by absence, 2026-12-10, "2-4 LGTM"), 2.2, "Second" (an objective inside the owner is used for every unknown of the owner that can affect it: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)") and 2.3. Derivation: `constraint[0]` reads both `up` and `t`, so it is a link and they are one part. With `up` true every `t` from 3 to 10 fits; with `up` false every `t` from 5 to 10. `minimize t` makes (true, 3) better than every other fitting candidate, so there is one best candidate and both unknowns are decided.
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

### cost-objective-on-a-strict-bound-decided-just-inside

- Tests: a `Money` objective is an objective like any other: pressing on a strict bound, it decides a value just inside it, with the note that the bound is strict, and no margin holds it off the bound.
- From: `examples/continuous_cost_min.ri` (the structure `CostMinBracket`, copied below without its comments, with a plain `auto`); the objectives sheet, question 5, its model. Was `cost-objective-keeps-its-floor`: the floor is gone.
- Rests on: objectives rulings, question 5, 2026-12-15, "Remove both (Recommended, held loosely)": "A cost objective is an objective like any other; margin is written in the constraint where it is wanted. The tradeoff form is no longer accepted. ... The cost examples move to "just inside the bound"". Shown: "`thickness > 2mm` with `minimize unit_cost * (thickness / 1mm)`: above 2 mm and at most 2.001 mm, with the note that the bound is strict". The second dialog of 2026-12-13, "Just inside the bound (Recommended)". `auto(free)` is not accepted for a value (question 4), so the source writes a plain `auto`; the answer is the same.
- Basis: RULED.
- Today: `crates/reify-eval/tests/continuous_cost_min_example_e2e.rs::continuous_cost_min_example_resolves_off_boundary_and_emits_info` asserts `thickness` strictly above 0.002 m and below 0.0025 m and exactly one `RobustnessFloorApplied` diagnostic; it measures 2.040 mm, the bound plus 2 % of it. That test and the example change at the switch (the plan's decision D14: the old engine is not changed before it).
- Needs: measure, objective, solve-report, real-search

```ri
module continuous_cost_min

import std.units

structure CostMinBracket {
    param thickness : Length = auto
    param unit_cost : Money = 5USD
    constraint thickness > 2mm
    minimize unit_cost * (thickness / 1mm)
}
```

| Path | Expect |
|---|---|
| CostMinBracket.thickness | decided: above 2 mm and at most 2.001 mm (settled by `minimize unit_cost * (thickness / 1mm)`, rank 0); the decision carries the note that the bound is strict (`strict-bound`) |
| CostMinBracket/constraint[0] | satisfied |
| CostMinBracket, notes | no other note: nothing says a floor or a margin was applied |

- Under the options not picked (question 5): "Keep both": 2.04 mm, with a note that the floor applied (the objectives sheet, question 5 table: 2 % of the 2 mm bound is 0.04 mm); the frozen version pinned this, as "above 2 mm and below 2.5 mm" with the note naming `cost_robustness_tradeoff`. "Remove the margin, keep the form": the answer above.
- Candidates: no: real-valued. None listed: no best exists over the reals, and a listed run decides the least listed value that fits, with no note (as `objective-on-a-strict-bound-decided-just-inside`). The entry runs with the searches only.
- Existing entry: none (leaf α₂ may point the corpus entry at the example once the example is rewritten at the switch; until then it copies the source).
- Parse: `47-cost-objective-on-a-strict-bound-decided-just-inside.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### cost-robustness-tradeoff-is-not-accepted

- Tests: the form `cost_robustness_tradeoff(cost, λ)` is a compile error of the second output, "not accepted".
- From: `examples/cost_robustness_tradeoff.ri` (the structure `TradeoffBlend`, without its comments, with a plain `auto`); the objectives sheet, question 5. Was `cost-robustness-tradeoff-sweeps-from-cost-to-middle`: its subject is gone. Its roots `TradeoffPureCost` and `TradeoffRobust` are the same error and are not carried; its root `CentralityReference`, which writes no objective, moved to `default-is-the-middle-of-the-widest-stretch-that-fits` (Part 9), where it answers 8 mm.
- Rests on: objectives rulings, question 5, 2026-12-15, "Remove both (Recommended, held loosely)": "The tradeoff form is no longer accepted. Leaf ν of the solve plan (task #11850) goes. ... The form can return later with a design of its own." Shown: "`minimize cost_robustness_tradeoff(c, 0.5)`: "compile error: not accepted"". Where it is raised: the plan's decision D14, the second output, with a code of its own; the old compiler is not changed before the switch.
- Basis: RULED. The error's code is leaf ψ₁'s to name.
- Today: `crates/reify-eval/tests/cost_robustness_tradeoff_example_e2e.rs::example_lambda_sweep_cost_optimum_blend_centre` pins the old engine's sweep (λ = 0 within 1e-5 m of 31/3 mm); it changes at the switch with the example (the plan's decision D14 and 5.7, "The tracked sources").
- Needs: refused-forms

```ri
module cost_robustness_tradeoff

import std.units

structure TradeoffBlend {
    param thickness : Length = auto
    param unit_cost : Money = 5USD

    constraint thickness > 1mm
    constraint thickness * 2 < 30mm

    minimize cost_robustness_tradeoff(unit_cost * (thickness / 1mm + 25mm / thickness), 0.5)
}
```

| Path | Expect |
|---|---|
| (file) | compile error of the second output: `cost_robustness_tradeoff` is not accepted; it names the line `minimize cost_robustness_tradeoff(...)` and says to write the cost as the objective and any margin in the constraint |

- Under the options not picked (question 5): "Keep both" and "Remove the margin, keep the form": the form is accepted. The frozen version pinned the old engine's sweep: λ = 1 within 0.01 mm of 5 mm; λ = 0 within 0.01 mm of 31/3 mm, the default "as written", which 3a's option replaced by 8 mm; λ = 0.5 strictly between, more than 1 mm from each.
- Candidates: no: other reason (a compile error).
- Existing entry: none.
- Parse: `48-cost-robustness-tradeoff-is-not-accepted.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### money-objective-on-a-feasible-region-is-decided-just-inside

- Tests: a `Money` objective on a region where points fit is decided like any objective, here just inside a strict bound, and never answers "no value fits".
- From: task #7632, its measured case (constraints `2*x > 60mm AND 2*x < HI` with `minimize 5 USD * (x / 1mm)`, one length `auto`; at `HI` from 62.5 mm to 200 mm the old floored solve held a point meeting every constraint and the floor, and returned `Infeasible`). The source is that case at `HI` = 200 mm. Was `floored-cost-objective-on-a-feasible-region-is-not-no-value`: the floor is gone (question 5), so the defect of #7632 cannot arise on the new engine; the entry stays as that case's regression, with the answer the rulings now give.
- Rests on: objectives rulings, question 5, 2026-12-15, "Remove both (Recommended, held loosely)": "A cost objective is an objective like any other". The second dialog of 2026-12-13, "Just inside the bound (Recommended)": "Decided: a value that fits and lies within the tolerance the solve states for its values ... The decision carries a note that the bound is strict". Specification Part 3, C2 ("A reason given is true").
- Basis: FOLLOWS. The values that fit are `x` above 30 mm and below 100 mm (2·`x` > 60 mm, 2·`x` < 200 mm); the objective 5 USD · `x`/mm rises with `x`, so it presses on the strict bound 30 mm (seat catalogue-tracer, Part 2, #49).
- Today: the old engine answers `Infeasible`, with the message `crates/reify-constraints/tests/robustness_floor.rs::wide_underivable_bracket_does_not_blame_a_satisfiable_margin` pins (task #7632).
- Needs: measure, objective, solve-report, real-search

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
| Floored.x | decided: above 30 mm and at most 30.001 mm (settled by `minimize unit_cost * (x / 1mm)`, rank 0); the decision carries the note that the bound is strict (`strict-bound`); never "no value fits" |
| Floored/constraint[0] | satisfied |

- Under the options not picked (question 5, "Keep both"): the frozen version's answer, "not "no value fits" (decided, or "none found" with its best point)", by the plan's leaf ν, which is cancelled.
- Candidates: no: real-valued. None listed, as `objective-on-a-strict-bound-decided-just-inside`.
- Existing entry: none.
- Parse: exit 0 (source unchanged). Compile not checked: the `and` of two comparisons is the task's own form; specification 2.6 proposes that writing it as two constraints changes no answer.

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

## Part 6. Who decides: claims by path

Every entry of this part writes an argument by path in a sub's braces, or holds a form that needs it, unless it says otherwise. Such a source does not parse until leaf ψ₂ of this plan lands (ruled 2026-12-15, "A leaf of the solve plan, now (Recommended)"), and its claims run once leaves ψ₃ (`path-argument`) and ψ₄ (`claim`) are built. An entry runs only when every word it needs is built, so leaf ψ₃'s signal is carried by files that need `path-argument` and not `claim`: `plain-value-by-path` (every file), the plain-value files of `what-cannot-be-claimed-is-a-compile-error`, and the `-name` and `-path` files of `two-assignments-in-one-braces-body-warn-and-the-first-wins`. Each entry says which of its roots are leaf ψ₃'s and which leaf ψ₄'s. "Leaf" below is the definition of the objectives sheet's model 1: `t` from 3 mm to 9 mm, `pub let mass = t * 2`; alone it decides `t` = 6 mm, the midpoint of 3 mm to 9 mm.

### claim-by-path-lets-a-container-decide-at-any-depth

- Tests: an `auto` a container writes by path for a parameter two levels down is the container's unknown: the leaf's constraints count for it, the container's objective chooses it, the leaf's own objective follows it, and with nothing written it takes the default.
- From: the objectives sheet, question 1, model 1 with the claim line (`Top`); seat design-claim, section 5 ("Confirmed after a claim": `Top5c`, `Top5d` and `Top5d` with `maximize`, here `TopBare`, `TopFollows`, `TopUser`).
- Rests on: objectives rulings, question 1, 2026-12-13, "Claim by path (Recommended)": "A container takes a decision at any depth by writing `auto` for it by path: `sub m : Mid { leaf.t = auto }`. The unknown is then the container's, so its constraints count and its objective chooses." Shown with it: "with the claim line `t` = 3 mm, decided by `Top`". `TopFollows`: 2a, 2026-12-13, "Like a constraint (Recommended)" (the leaf's objective is inside the owner and is used). `TopUser`: 2b, 2026-12-13, "User before used (Recommended)". `TopBare`: 3a, 2026-12-14, "By what fits (Recommended)". Specification 2.8, "A claim".
- Basis: RULED (`Top`). FOLLOWS (`TopBare`, `TopFollows`, `TopUser`). Traces: `Top`: `minimize 2·t` over 3 mm to 9 mm, 3 mm. `TopBare`: no objective; the stretch is 3 mm to 9 mm, 6 mm. `TopFollows`: `LeafMin`'s `minimize t` is used; with `t >= 5mm`, 5 mm. `TopUser`: `TopUser`'s `maximize` (rank 0) before `LeafMin`'s `minimize t` (rank 1): 9 mm (seat design-claim, section 5).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search, path-argument, claim

```ri
structure def Leaf    { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid     { sub leaf : Leaf }
structure def Top     { sub m : Mid { leaf.t = auto }   minimize self.m.leaf.mass }
structure def TopBare { sub m : Mid { leaf.t = auto } }

structure def LeafMin    { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def MidMin     { sub leaf : LeafMin }
structure def TopFollows { sub m : MidMin { leaf.t = auto }   constraint self.m.leaf.t >= 5mm }
structure def TopUser    { sub m : MidMin { leaf.t = auto }   constraint self.m.leaf.t >= 5mm   maximize self.m.leaf.t }
```

| Path | Expect |
|---|---|
| Top.m.leaf.t | 3 mm (decided, `Top`'s unknown `Top/auto[m.leaf.t]`; settled by `minimize self.m.leaf.mass`, rank 0); with the searches, within the tolerance the search states |
| Top.m.leaf.mass | 6 mm |
| Top.m.leaf, problem | lists no unknown: the leaf decides nothing for `t` |
| TopBare.m.leaf.t | 6 mm (decided; settled by the default, stretch 3 mm to 9 mm: the leaf's bounds count for `TopBare`'s unknown); with the searches, within the tolerance the search states |
| TopFollows.m.leaf.t | 5 mm (decided; settled by `LeafMin`'s `minimize t`, rank 0); with the searches, within the tolerance the search states |
| TopUser.m.leaf.t | 9 mm (decided; settled by `maximize self.m.leaf.t`, rank 0); with the searches, within the tolerance the search states |
| TopUser, ranks of the part {`m.leaf.t`} | rank 0: `maximize self.m.leaf.t`, writer `TopUser`, narrowed; rank 1: `minimize t`, writer `TopUser.m.leaf`, not reached |

- Under the options not picked (question 1): "Never deeper than one level": `Top` cannot be written; with `Mid` rewritten to pass a parameter, 3 mm. "Handed down (inheritance)": as written without the claim, `t` = 3 mm, decided by `leaf`. "Taken by reading": 3 mm, decided by `Top` (the objectives sheet, question 1 table). If the leaf's bounds did not count for a claimed unknown, `TopBare` would answer "none found" (no bound on either side, so the stretch runs to the range setting's edges) (seat design-claim, section 5).
- Candidates: partly. `Top`, `TopFollows`, `TopUser`: no: real-valued (objectives at bounds); illustrative `Top/auto[m.leaf.t]`: 3mm, 6mm, 9mm. `TopBare/auto[m.leaf.t]`: yes, by halving [GATE θ₁, point 19]: 2mm, 3mm, 6mm, 9mm, 10mm; the list meets the rule.
- Existing entry: none.
- Parse: `52-claim-by-path-lets-a-container-decide-at-any-depth.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `52-claim-by-path-lets-a-container-decide-at-any-depth-nodots.ri`, exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### two-walls-claimed-let-an-assembly-limit-count

- Tests: two parts' thicknesses claimed at one level let an assembly's limit count for them and its objective choose them; claimed with no objective, two tied real unknowns wait for the search for rooms; left unclaimed, each part decides its own and the limit only checks, its report naming the lines that would claim them.
- From: the objectives sheet, question 1, model 2: with `t = auto` in each sub's braces (`AsmClaimed`), the same without its `minimize` (`AsmNoObjective`, seat catalogue-tracer, Part 3, N3), and without its `minimize` and without the claims (`AsmUnclaimed`). Model 2 as written, unclaimed with its `minimize`, is a compile error: `objective-that-can-choose-nothing-is-a-compile-error`. Its claims are at one level, today's syntax: it writes no path.
- Rests on: objectives rulings, question 1, 2026-12-13, "Claim by path (Recommended)". Shown with it: "Two `Wall`s under `Asm` with `a.t + b.t >= 14mm` and `t = auto` in each sub's braces: 9 mm and 5 mm." `AsmNoObjective`: 3b, 2026-12-14, "Rooms, confirmed when built (Recommended)": "Until its search is built such a part answers the failure "not built yet"." `AsmUnclaimed`: the ruling of 2026-11-25 that a constraint outside the owner only checks, and the objectives sheet's question 1 table, row "Model 2 without its `minimize`, as written". The hint: the plan's decision D20. Specification 2.8, "A constraint that reads an unknown decided below".
- Basis: RULED (`AsmClaimed`, as shown). FOLLOWS (`AsmNoObjective`'s failure "not built yet": 3b's option says such a part answers it, and this model was not shown with it; `AsmNoObjective`'s rooms answer, which is confirmed when built [GATE θ₂, the rooms models]; `AsmUnclaimed`'s values and verdict). PROPOSED (the hint). Traces: `AsmClaimed`: the terms 2·`a.t` and 3·`b.t`, tied by the limit, one part; on `a.t` + `b.t` = 14 the sum is 2·`a.t` + 3·(14 − `a.t`) = 42 − `a.t`, least at `a.t` = 9; so 9 mm and 5 mm, mass 33 (at 5 and 9 it is 37). `AsmNoObjective`, by rooms: at `a.t` = `b.t` = s the rooms are 2s − 14 and 9 − s, equal at s = 23/3 = 7.667 mm, least room 4/3 mm, and no other candidate has it (seat catalogue-tracer, Part 3, N3). `AsmUnclaimed`: each wall's default, (3 + 9) / 2 = 6 mm; 6 + 6 = 12 < 14, violated.
- Needs: counts, groups, measure, reference, objective, solve-report, real-search, default-search, rooms-search, decided-below

```ri
structure def Wall { param rho : Real   param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * rho }
structure def AsmClaimed { sub a : Wall { rho = 2   t = auto }   sub b : Wall { rho = 3   t = auto }
                           constraint self.a.t + self.b.t >= 14mm
                           minimize self.a.mass + self.b.mass }
structure def AsmNoObjective { sub a : Wall { rho = 2   t = auto }   sub b : Wall { rho = 3   t = auto }
                               constraint self.a.t + self.b.t >= 14mm }
structure def AsmUnclaimed { sub a : Wall { rho = 2 }   sub b : Wall { rho = 3 }
                             constraint self.a.t + self.b.t >= 14mm }
```

| Path | Expect |
|---|---|
| AsmClaimed.a.t | 9 mm (decided; settled by `minimize self.a.mass + self.b.mass`, rank 0); with the searches, within the tolerance the search states |
| AsmClaimed.b.t | 5 mm (decided; the same); with the searches, within the tolerance the search states |
| AsmClaimed/constraint[0] | satisfied |
| AsmNoObjective's solve of `a.t` and `b.t` | failure "not built yet", naming the kind (several tied real unknowns that no objective reads) and the rooms leaf, leaf μ₂ |
| AsmNoObjective.a.t, AsmNoObjective.b.t, once `rooms-search` is built | 7.667 mm each (23/3 mm, decided; settled by the default) [GATE θ₂, the rooms models]; with the searches, within the tolerance the search states |
| AsmUnclaimed.a.t, AsmUnclaimed.b.t | 6 mm each (decided, each by its own wall's solve; settled by the default, stretch 3 mm to 9 mm) |
| AsmUnclaimed/constraint[0] | violated; its report names `a.t` and `b.t`, decided inside `Wall`, and the lines that would claim them, `sub a : Wall { rho = 2   t = auto }` and `sub b : Wall { rho = 3   t = auto }` |
| AsmUnclaimed, compile | no error and no warning: a constraint that reads an unknown decided below raises nothing at compile time |

- Under the options not picked (question 1): "Handed down (inheritance)": as written with its `minimize`, 3 mm and 3 mm, the limit violated. "Taken by reading": 9 mm and 5 mm only if the limit is also made to count; otherwise 3 and 3, violated (the objectives sheet, question 1 table). Under 3b's "No default for tied unknowns": `AsmNoObjective` not unique. Without the hint (seat design-claim, section 7, option N): the same verdict, its report naming the unknowns only.
- Candidates: partly. `AsmClaimed`: no: real-valued. Illustrative `AsmClaimed/auto[a.t]`: 5mm, 9mm; `AsmClaimed/auto[b.t]`: 5mm, 9mm. `AsmNoObjective`: no: other reason (a failure today). `AsmUnclaimed`: yes, by halving [GATE θ₁, point 19], each wall's `t`: 2mm, 3mm, 6mm, 9mm, 10mm.
- Existing entry: related, `unknowns/definition-autos-only-checked-by-parent` (two parts' own unknowns under a parent's checks).
- Parse: `53-two-walls-claimed-let-an-assembly-limit-count.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### plain-value-by-path

- Tests: an argument written by path in a sub's braces sets a parameter two levels down; a path through a name that is not a sub is a compile error naming the hop and the definition it was looked for in; a plain value by path through a guarded sub is given where the sub is present, violates the built-in verdict on the arguments where it is absent, and is silent under the same guard; where a definition in between already set the parameter, the value written furthest out holds. Every root is leaf ψ₃'s: none writes `auto` by path, so none needs `claim`. Their counterparts that write `auto` are leaf ψ₄'s, in `claim-through-a-guarded-sub` and `two-definitions-write-one-parameter-the-outermost-holds`.
- From: the STEP assembly import plan (`docs/prds/v0_6/step-assembly-import.md`, decision D10; task #8061), the path form for a plain value; seat design-claim, section C, P1 (its signal). `TopP1`, `TopP1off` and `TopP1guarded` were roots of `claim-through-a-guarded-sub`, written by the amendment for the option's "The same for a plain value by path"; `TopS4` was a root of `two-definitions-write-one-parameter-the-outermost-holds` (seat design-claim, section 3). They moved here so that leaf ψ₃'s signal does not wait on leaf ψ₄.
- Rests on: PROPOSED. The path form for a plain value is that plan's ("every hop but the last is a sub, the last is a parameter, an unknown hop is an error"); on the new engine it is leaf ψ₃'s, its grammar leaf ψ₂'s (the plan's decision D17 and 12.2, leaves ψ₂ and ψ₃; specification 2.8, "What a path names"). Who builds the grammar, the amendment rulings, 2026-12-15, "A leaf of the solve plan, now (Recommended)": "A new leaf builds the grammar, the editor's grammar and the syntax tree for a dotted path in braces now." The objectives rulings' question 1 option: "Stands on task #8061, which builds the path form for plain values." `TopP1`, `TopP1off`, `TopP1guarded`: the amendment rulings, 2026-12-15, "Checked when evaluated (Recommended)": "Where the sub is absent, the built-in verdict on the sub's arguments is violated and says to guard the claim. Written `leaf.t = auto where has_leaf` it is silent. The same for a plain value by path." `TopS4`: the amendment rulings, 2026-12-15, "The outermost line holds (Recommended)": "For one parameter the argument written furthest out is used, plain or `auto`; what it replaces decides nothing there." Specification 2.8, "Through a guarded sub" and "Written twice".
- Basis: PROPOSED (`UsePath`, `BadHop`). FOLLOWS (`TopP1`, `TopP1off`, `TopP1guarded`: "The same for a plain value by path", not shown on a model; `TopS4`: "plain or `auto`", not shown on a model). Traces: `UsePath`: the argument reaches `w` through `mid` and `leaf`, both single subs: 7 mm. `TopP1`: `m.has_leaf` is its default, true, so `m.leaf` is present and is given `t` = 5 mm; 5 mm lies in 3 mm to 9 mm, so both of `Leaf`'s constraints hold and there is no unknown. `TopP1off`: `m.has_leaf` is false, so `m.leaf` is absent; the argument by path is given to a member that is absent, so `m`'s verdict on its arguments is violated (the instance plan's D10(a), applied to a path); nothing else is violated (`MidG` and `TopP1off` write no constraint; `Leaf`'s are absent with it): violated 1. `TopP1guarded`: the guard `has_leaf` in `m`'s braces reads `m`'s own parameter, false, so the argument is not given and the verdict skips it; violated 0. `TopS4`: `Mid5` writes `t = 5mm` for its leaf and `TopS4` writes `leaf.t = 4mm` further out; the outer one holds: 4 mm, inside 3 mm to 9 mm.
- Files: four. `UsePath` and the three guarded roots compile; `BadHop` is a compile error; `TopS4` compiles.
- Needs: path-argument (every file)

```ri
// file plain-value-by-path
structure def LeafW { param w : Length = 3mm }
structure def MidW  { sub leaf : LeafW }
structure def Outer { sub mid : MidW }
structure def UsePath { sub s : Outer { mid.leaf.w = 7mm } }

// file plain-value-by-path-bad-hop
structure def LeafW { param w : Length = 3mm }
structure def MidW  { sub leaf : LeafW }
structure def Outer { sub mid : MidW }
structure def BadHop { sub s : Outer { mid.bogus.w = 7mm } }

// file plain-value-by-path-guarded
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def MidG  { param has_leaf : Bool = true   sub leaf : Leaf where has_leaf }
structure def TopP1        { sub m : MidG { leaf.t = 5mm } }
structure def TopP1off     { sub m : MidG { has_leaf = false   leaf.t = 5mm } }
structure def TopP1guarded { sub m : MidG { has_leaf = false   leaf.t = 5mm where has_leaf } }

// file plain-value-by-path-written-twice
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid5  { sub leaf : Leaf { t = 5mm } }
structure def TopS4 { sub m : Mid5 { leaf.t = 4mm } }
```

| Path | Expect |
|---|---|
| UsePath.s.mid.leaf.w | 7 mm (without the path argument, its default 3 mm) |
| (file `BadHop`) | compile error of the second output naming the hop `bogus` and `MidW`, in which no sub of that name exists |
| (file `TopP1`, `TopP1off`, `TopP1guarded`), compile | no error and no warning: every root compiles |
| TopP1.m.leaf.t | 5 mm (given; no unknown) |
| TopP1.m/arguments | satisfied |
| TopP1off.m.leaf | absent |
| TopP1off.m/arguments | violated, about the absent `leaf`; its message says to write `leaf.t = 5mm where has_leaf` |
| TopP1off/summary | violated 1, undetermined 0, failed 0 |
| TopP1guarded.m.leaf | absent |
| TopP1guarded.m/arguments | satisfied (the argument's own guard is false, so it is not given) |
| TopP1guarded/summary | violated 0, undetermined 0, failed 0 |
| TopS4.m.leaf.t | 4 mm (given; no unknown) |

- Under the option not picked on who builds the path form ("Wait for #8061"): the same answers, once #8061 lands, after the switch. Under the options not picked for a guarded sub (2026-12-15): "Compile error unless same guard": `TopP1` and `TopP1off` are compile errors at their path line, which is not under the guard of `leaf`; `TopP1guarded` compiles and answers as above. "Present with the sub, silently": `TopP1off` compiles with `m.leaf` absent, `m/arguments` satisfied, nothing reported. Under the options not picked for a parameter written twice (2026-12-15): "Already written is an error" and "Only an auto can be taken over": `TopS4` a compile error naming `Mid5`'s `t = 5mm` (seat design-claim, section 3 table).
- Note: the path form of the verdict and of an absent member is the corpus's own, as in `claim-through-a-guarded-sub`: the verdict holds no string, and the message rows are the session layer's wording (task #10551).
- Candidates: no: other reason (nothing is solved).
- Existing entry: none. One tracked fixture already writes the form (the objectives sheet, question 1, "What each costs"). Related: `instances-and-arguments/argument-to-absent-parameter-violates-arguments-verdict` (an argument to an absent parameter, one level).
- Parse: `54-plain-value-by-path.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `54-plain-value-by-path-nodots.ri`, exit 0; `54-plain-value-by-path-bad-hop.ri` exit 1, the same reason; `54-plain-value-by-path-bad-hop-nodots.ri` exit 0; `54-plain-value-by-path-guarded.ri` exit 1, the same reason; `54-plain-value-by-path-guarded-nodots.ri` exit 0; `54-plain-value-by-path-written-twice.ri` exit 1, the same reason; `54-plain-value-by-path-written-twice-nodots.ri` exit 0. The guarded assignment `t = 5mm where on` at one level in a sub's braces parses today (`58-claim-through-a-guarded-sub-onelevel-guard.ri`, exit 0). No `ERROR` or `MISSING` node in any tree that exited 0.

### what-cannot-be-claimed-is-a-compile-error

- Tests: an argument by path, `auto` or a plain value, whose hop is a `let`, whose last name is a `let`, or whose hop is a list sub is a compile error naming what the name is; a part that holds its child in a `let`, or its unknown in a typed `let`, keeps that decision. The three roots that write `auto` (`TopV3`, `TopX`, `TopR`) are leaf ψ₄'s; the three that write a plain value (`TopV3Plain`, `TopXPlain`, `TopRPlain`) are leaf ψ₃'s, which raises these errors for any path argument, and need no `claim`.
- From: seat design-claim, section 4 (`TopV3`), section 5 (model (d)) and section 2 (`TopR`); the plan's decision D18. The plain-value roots are the amendment's, the same three sources with `5mm` in place of `auto` and no objective.
- Rests on: PROPOSED. The plan's decision D18 (PLAN): every hop is a single sub, and the last name is a parameter, whatever its default; a `let`, a value held in a `let` or a parameter, a port and a `priv` sub are not hops, and a `let` is not a last name, so a definition keeps a decision to itself with `let x : T = auto` and opens it with a `param`; a hop that is a list or keyed collection is the compile error "not accepted yet", which says to name the subs. The language specification's 4.7: a `let` "cannot be set from outside"; Leo's ruling recorded in the instance plan's decision D13, item 14 (a read of a non-`pub` `let` from another definition is a compile error). Specification 2.8, "What a path names", and Part 5, point 16 (a hop that is a collection).
- Basis: PROPOSED (all six files).
- Files: six, each a compile error.
- Needs: the `auto` files (`-let-hop`, `-let-last`, `-list-hop`): path-argument, claim. The plain-value files (`-let-hop-plain`, `-let-last-plain`, `-list-hop-plain`): path-argument

```ri
// file what-cannot-be-claimed-is-a-compile-error-let-hop
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def MidL  { pub let leaf = Leaf() }
structure def TopV3 { sub m : MidL { leaf.t = auto } }

// file what-cannot-be-claimed-is-a-compile-error-let-last
structure def LeafX { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm   pub let mass = x * 2 }
structure def MidX  { sub leaf : LeafX }
structure def TopX  { sub m : MidX { leaf.x = auto }   minimize self.m.leaf.mass }

// file what-cannot-be-claimed-is-a-compile-error-list-hop
structure def Rib  { param t : Length = auto   constraint t >= 2mm   constraint t <= 10mm   pub let mass = t * 2 }
structure def Deck { sub ribs : List<Rib>   constraint ribs.count == 3 }
structure def TopR { sub d : Deck { ribs.t = auto } }

// file what-cannot-be-claimed-is-a-compile-error-let-hop-plain
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def MidL  { pub let leaf = Leaf() }
structure def TopV3Plain { sub m : MidL { leaf.t = 5mm } }

// file what-cannot-be-claimed-is-a-compile-error-let-last-plain
structure def LeafX { let x : Length = auto   constraint x >= 3mm   constraint x <= 9mm   pub let mass = x * 2 }
structure def MidX  { sub leaf : LeafX }
structure def TopXPlain { sub m : MidX { leaf.x = 5mm } }

// file what-cannot-be-claimed-is-a-compile-error-list-hop-plain
structure def Rib  { param t : Length = auto   constraint t >= 2mm   constraint t <= 10mm   pub let mass = t * 2 }
structure def Deck { sub ribs : List<Rib>   constraint ribs.count == 3 }
structure def TopRPlain { sub d : Deck { ribs.t = 5mm } }
```

| Path | Expect |
|---|---|
| (file `TopV3`) | compile error naming the hop `leaf`, a `let` of `MidL`: a value held in a `let` cannot be reached into; `MidL` keeps `leaf.t`, which it decides as 6 mm without the line |
| (file `TopX`) | compile error naming `x`, a `let` of `LeafX`: a `let` cannot be set from outside; `LeafX` keeps `x` (6 mm) |
| (file `TopR`) | compile error naming the hop `ribs`, a list sub: a claim through a list or keyed collection is not accepted yet; it names named subs as the way to write it today |
| (file `TopV3Plain`) | compile error naming the hop `leaf`, a `let` of `MidL`: a value held in a `let` cannot be reached into |
| (file `TopXPlain`) | compile error naming `x`, a `let` of `LeafX`: a `let` cannot be set from outside |
| (file `TopRPlain`) | compile error naming the hop `ribs`, a list sub: a path through a list or keyed collection is not accepted yet; it names named subs as the way to write it today |

- Under the options weighed and not taken (seat design-claim, section 5, option iii: a typed `let` may be claimed): `TopX` 3 mm (`x` would be `TopX`'s, the bounds 3 mm to 9 mm would count, and the objective is twice `x`). Seat design-claim, section 2: one unknown per element, `TopR` three unknowns; one shared value, one. Which of these two a list claim means is not decided: the question is held by the plan's decision task for the claims the path form does not reach, and comes to Leo with that design (the plan's section 11; specification Part 5, point 16).
- Candidates: no: other reason (compile errors).
- Existing entry: none.
- Parse: `55-what-cannot-be-claimed-is-a-compile-error-let-hop.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `55-what-cannot-be-claimed-is-a-compile-error-let-hop-nodots.ri`, exit 0; `55-what-cannot-be-claimed-is-a-compile-error-let-last.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `55-what-cannot-be-claimed-is-a-compile-error-let-last-nodots.ri`, exit 0; `55-what-cannot-be-claimed-is-a-compile-error-list-hop.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `55-what-cannot-be-claimed-is-a-compile-error-list-hop-nodots.ri`, exit 0; the three plain-value files, `55-what-cannot-be-claimed-is-a-compile-error-let-hop-plain.ri`, `-let-last-plain.ri` and `-list-hop-plain.ri`, each exit 1 for the same reason, and each with its dotted assignment removed (`-plain-nodots.ri`) exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### two-definitions-write-one-parameter-the-outermost-holds

- Tests: where a definition in between already set or claimed a parameter and an outer definition writes it again, the argument written furthest out holds, plain or `auto`, and what it replaces decides nothing in that instance.
- From: seat design-claim, section 3 and its question 1 (`Root` over `TopD`; `TopS1` over `Mid5`). Both roots write `auto` by path and are leaf ψ₄'s. The plain-value root `TopS4` (an outer `leaf.t = 4mm` over `Mid5`'s `t = 5mm`: 4 mm) is leaf ψ₃'s and moved to `plain-value-by-path`, so that ψ₃'s signal does not wait on ψ₄.
- Rests on: the amendment rulings, 2026-12-15, "The outermost line holds (Recommended)". The option: "For one parameter the argument written furthest out is used, plain or `auto`; what it replaces decides nothing there. Root: 7 mm, its limit met, Top's `minimize` still used. Claims compose: a library assembly that claims its parts' unknowns does not bar an assembly above it. A part that needs a value to hold writes a constraint, which still counts." Shown: `Root` over `Top` (here `TopD`), `t` = 7 mm, decided by `Root`; "`Mid5 { sub leaf : Leaf { t = 5mm } }` used as `sub m : Mid5 { leaf.t = auto }` under the same `minimize`: 3 mm" (here `TopS1`). Specification 2.8, "Written twice". `Root`'s `TopD` objective is used for `Root`'s unknown by 2a.
- Basis: RULED (as shown: `Root` 7 mm, its limit met; `TopS1`, the `Mid5` model, 3 mm). FOLLOWS (`Root.top`'s `problem`: not shown). Traces (seat design-claim, section 3): `Root`: the unknown is `Root`'s; `Leaf`'s bounds and `TopD`'s `minimize` are inside `Root`; least `t` with `t` ≥ 7 mm is 7 mm. `TopS1`: `TopS1`'s unknown; `Mid5`'s `t = 5mm` is replaced; `minimize 2·t` over 3 mm to 9 mm, 3 mm.
- Files: one per root (kept as written before the ruling; each answers alike under the option picked).
- Needs: counts, measure, reference, objective, solve-report, real-search, path-argument, claim

```ri
// file two-definitions-write-one-parameter-the-outermost-holds-root
structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid  { sub leaf : Leaf }
structure def TopD { sub m : Mid { leaf.t = auto }   minimize self.m.leaf.mass }
structure def Root { sub top : TopD { m.leaf.t = auto }   constraint self.top.m.leaf.t >= 7mm }

// file two-definitions-write-one-parameter-the-outermost-holds-mid5
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid5  { sub leaf : Leaf { t = 5mm } }
structure def TopS1 { sub m : Mid5 { leaf.t = auto }   minimize self.m.leaf.mass }
```

| Path | Expect |
|---|---|
| Root.top.m.leaf.t | 7 mm (decided, `Root`'s unknown; settled by `TopD`'s `minimize self.m.leaf.mass`, rank 0); with the searches, within the tolerance the search states |
| Root/constraint[0] | satisfied |
| Root.top, problem | lists no unknown for `m.leaf.t`: `TopD`'s claim decides nothing in that instance |
| TopS1.m.leaf.t | 3 mm (decided, `TopS1`'s unknown; settled by `minimize self.m.leaf.mass`, rank 0); with the searches, within the tolerance the search states |

- Under the options not picked: "Already written is an error": `Root` a compile error naming `TopD`'s `leaf.t = auto`, and without `Root`'s line 3 mm with `Root/constraint[0]` violated though 7 mm to 9 mm fit; `TopS1` a compile error naming `Mid5`'s `t = 5mm`. "Only an auto can be taken over": `Root` 7 mm; `TopS1` a compile error (seat design-claim, section 3 table).
- Candidates: no: real-valued (`minimize` at a bound). Illustrative `Root/auto[top.m.leaf.t]`: 6mm, 7mm, 9mm; `TopS1/auto[m.leaf.t]`: 3mm, 5mm, 9mm.
- Existing entry: none.
- Parse: `56-two-definitions-write-one-parameter-the-outermost-holds-root.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `56-two-definitions-write-one-parameter-the-outermost-holds-root-nodots.ri`, exit 0; `56-two-definitions-write-one-parameter-the-outermost-holds-mid5.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `56-two-definitions-write-one-parameter-the-outermost-holds-mid5-nodots.ri`, exit 0. The plain-value file `TopS4` moved to `plain-value-by-path` (`54-plain-value-by-path-written-twice.ri`). No `ERROR` or `MISSING` node in any tree that exited 0.

### two-assignments-in-one-braces-body-warn-and-the-first-wins

- Tests: two assignments to one parameter in one braces body give a compile warning naming the second, and the first holds, for a name and for a path, plain or `auto`.
- From: seat design-claim, section 3, "Two writers in one braces body" (`TopS5`); the plan's decision D19.
- Rests on: the language's rule as it stands for braces, not a ruling of Leo's: the language specification's 4.9, "In the block form `sub x : T { ... }`, assigning a field twice is a warning, and the first assignment wins." The old compiler pins it: `crates/reify-compiler/tests/harness_langcore/spec_param_override_compile_tests.rs::non_auto_override_duplicate_in_body_warns_first_wins` and `crates/reify-compiler/tests/harness_auto_binding/auto_sub_override_tests.rs::sub_override_auto_duplicate_inline_path_emits_warning`. Carrying it to a path and to `auto` is the plan's decision D19: "no new rule: the language specification's 4.9 holds on the new engine as on the old compiler (a warning, and the first assignment wins), for a name and a path alike, plain or `auto`", built by leaf ψ₃. The ruling of 2026-12-15, "The outermost line holds", is about two definitions, not two lines of one braces body, and does not decide this.
- Basis: PROPOSED (the plan's decision).
- Today: on the new engine the instance layer takes the last argument with no diagnostic (`crates/reify-eval-instances/src/written_arguments.rs::WrittenArguments::for_parameter`, which returns the last argument written for the parameter): `TwoPlain.p.w` would be 6 mm. Leaf ψ₃ makes the new engine follow the rule.
- Files: one per root (a warning is the file's). `TwoPlain` parses today.
- Needs: path-argument (`TwoPath`, `TwoAuto`), claim (`TwoAuto`); `TwoPlain`: path-argument (leaf ψ₃ owns the rule for a name too)

```ri
// file two-assignments-in-one-braces-body-warn-and-the-first-wins-name
structure def LeafP    { param w : Length = 3mm }
structure def TwoPlain { sub p : LeafP { w = 5mm   w = 6mm } }

// file two-assignments-in-one-braces-body-warn-and-the-first-wins-path
structure def LeafP   { param w : Length = 3mm }
structure def MidP    { sub leaf : LeafP }
structure def TwoPath { sub m : MidP { leaf.w = 5mm   leaf.w = 6mm } }

// file two-assignments-in-one-braces-body-warn-and-the-first-wins-auto
structure def Leaf    { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid     { sub leaf : Leaf }
structure def TwoAuto { sub m : Mid { leaf.t = 5mm   leaf.t = auto } }
```

| Path | Expect |
|---|---|
| (file `TwoPlain`) | compile warning naming the second `w = 6mm` |
| TwoPlain.p.w | 5 mm |
| (file `TwoPath`) | compile warning naming the second `leaf.w = 6mm` |
| TwoPath.m.leaf.w | 5 mm |
| (file `TwoAuto`) | compile warning naming `leaf.t = auto` |
| TwoAuto.m.leaf.t | 5 mm; `TwoAuto` has no unknown |

- Under the other forms weighed (seat design-claim, section 3, D2): a compile error where either assignment is `auto` (`TwoAuto`).
- Candidates: no: other reason (nothing is solved).
- Existing entry: none.
- Parse: `57-two-assignments-in-one-braces-body-warn-and-the-first-wins-name.ri` exit 0; `57-two-assignments-in-one-braces-body-warn-and-the-first-wins-path.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `57-two-assignments-in-one-braces-body-warn-and-the-first-wins-path-nodots.ri`, exit 0; `57-two-assignments-in-one-braces-body-warn-and-the-first-wins-auto.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `57-two-assignments-in-one-braces-body-warn-and-the-first-wins-auto-nodots.ri`, exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### claim-through-a-guarded-sub

- Tests: a claim by path through a guarded sub compiles; where the sub is present the unknown is the claimer's; where it is absent the built-in verdict on the arguments of the sub the braces are written on is violated, and says to write the claim under the same guard; written under that guard, nothing is given and nothing is reported; a guard that an unknown the claimer chooses with the claimed one can affect is the kind that answers "not built yet". Every root writes `auto` by path and is leaf ψ₄'s; the same three cases for a plain value, leaf ψ₃'s, are the file `plain-value-by-path-guarded` of `plain-value-by-path`.
- From: seat design-claim, section 1 (`TopG1`, `TopG1off`, `TopG3`); the amendment rulings of 2026-12-15, the model shown with "Checked when evaluated" (`TopG1`, `TopG1off`, and the claim written under `where has_leaf`, here `TopG1guarded`); the plan's 5.7, first row, and leaf ψ₄. The plain-value roots `TopP1`, `TopP1off`, `TopP1guarded` that this entry held moved to `plain-value-by-path`, so that leaf ψ₃'s signal does not wait on leaf ψ₄.
- Rests on: the amendment rulings, 2026-12-15, "Checked when evaluated (Recommended)". The option: "Your ruling of 2026-11-26 for an argument given to an absent parameter, applied to a path. It compiles. Where the sub is absent, the built-in verdict on the sub's arguments is violated and says to guard the claim. Written `leaf.t = auto where has_leaf` it is silent. The same for a plain value by path." Shown: "`sub m : MidG { has_leaf = false   leaf.t = auto }`: compiles; `check` fails: the verdict on `m`'s arguments is violated: `leaf` is absent; write `leaf.t = auto where has_leaf`. With that guard written: no leaf, no unknown, nothing reported." Before it, to a first form of the question, Leo asked: "I think that the conclusion was that it's only legal where the accessor is guarded by the same guard (or a strictly narrower one), and it's a compile error other wise. Which seems, for consistency's sake, like it should apply here. Can you find any record of that? What do you think?" The record sent to him: that rule was the language specification's 8.10, removed by him on 2026-11-26 (the instance plan's decision D13), and the closer precedent of the same day, the instance plan's decision D10, item (a): an argument given to an absent parameter compiles, and the built-in verdict on the instance's arguments is violated, "and its message says to put the assignment under the same guard". Specification 2.8, "Through a guarded sub". `TopG3`: not in that dialog, and the plan's (specification 2.8, its PROPOSED sentence, and Part 5, point 7; leaf ψ₄ in 12.2): a guard on the path that an unknown of the claimer's own group can affect answers "not built yet" naming task #11864, as at one level today (the entry `structure-controlled-by-same-solve-unknown`).
- Basis: RULED (as shown: `TopG1` 5 mm, decided by `TopG1`; `TopG1off` compiles and the verdict on `m`'s arguments is violated, naming `leaf` and saying to write `leaf.t = auto where has_leaf`; `TopG1guarded` no leaf, no unknown, nothing reported). FOLLOWS (the summaries). PROPOSED (`TopG3`: the plan's). Traces: `TopG1`: `m.has_leaf` is its default, true, so `m.leaf` is present; the claim makes `t` `TopG1`'s unknown; the `==` pins 5 mm, inside 3 mm to 9 mm. `TopG1off`: `m.has_leaf` is false, so `m.leaf` is absent; the argument written by path for `leaf.t` is given to a member that is absent, so `m`'s verdict on its arguments is violated (D10(a) applied to a path); there is no unknown; nothing else is violated (`MidG` and `TopG1off` write no constraint; `Leaf`'s are absent with it): violated 1. `TopG1guarded`: the guard `has_leaf` in `m`'s braces reads `m`'s own parameter (a name the sub's definition declares is the sub's, the language specification's braces scope), false, so the argument is not given and is skipped by the verdict; `m.leaf` absent; no unknown; violated 0. `TopG3`: `u` can affect the guard of `m.leaf` through the argument `wide`; the constraint ties `u` to the claimed unknown; one group, one unknown of which controls another's presence.
- Files: one; every root compiles.
- Needs: counts, groups, measure, reference, solve-report, real-search, path-argument, claim

```ri
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def MidG  { param has_leaf : Bool = true   sub leaf : Leaf where has_leaf }
structure def TopG1        { sub m : MidG { leaf.t = auto }   constraint self.m.leaf.t == 5mm }
structure def TopG1off     { sub m : MidG { has_leaf = false   leaf.t = auto } }
structure def TopG1guarded { sub m : MidG { has_leaf = false   leaf.t = auto where has_leaf } }

structure def MidWide { param wide : Bool   sub leaf : Leaf where wide }
structure def TopG3 { let u : Length = auto   constraint u >= 3mm   constraint u <= 9mm
                      sub m : MidWide { wide = self.u > 5mm   leaf.t = auto }
                      constraint self.m.leaf.t <= self.u }
```

| Path | Expect |
|---|---|
| TopG1.m.leaf.t | 5 mm (decided, `TopG1`'s unknown `TopG1/auto[m.leaf.t]`; settled: pinned); with the searches, within the tolerance the search states |
| TopG1.m/arguments | satisfied |
| (file), compile | no error and no warning: every root compiles |
| TopG1off.m.leaf | absent |
| TopG1off/auto[m.leaf.t] | absent: no unknown, no decision |
| TopG1off.m/arguments | violated, about the absent `leaf`; its message says to write `leaf.t = auto where has_leaf` |
| TopG1off/summary | violated 1, undetermined 0, failed 0 |
| TopG1off, `check` | fails |
| TopG1guarded.m.leaf | absent |
| TopG1guarded/auto[m.leaf.t] | absent: no unknown, no decision |
| TopG1guarded.m/arguments | satisfied (the argument's own guard is false, so it is not given) |
| TopG1guarded/summary | violated 0, undetermined 0, failed 0 |
| TopG3's solve of `u` and `m.leaf.t` | failure "not built yet", naming the kind (an unknown whose presence another unknown of its own group can affect) and task #11864 |

- Under the options not picked: "Compile error unless same guard": `TopG1`, `TopG1off` and `TopG3` are compile errors at their path line, which is not under the guard of `leaf`; `TopG1guarded` compiles and answers as above. "Present with the sub, silently": `TopG1off` compiles with `m.leaf` absent, no unknown, `m/arguments` satisfied, nothing reported, `check` passes; the other roots as above.
- Note: the path form of the verdict and of an absent member is the corpus's own, from `instances-and-arguments/argument-to-absent-parameter-violates-arguments-verdict` (`Asm.p/arguments`, verdict violated; `Asm.p.t`, presence absent), whose basis quotes D10(a). As there, the verdict holds no string: it is about the absent member's ref, and the session layer (task #10551) words the message (the instance plan, "As built (θ₁, #10647)"); the message rows are that wording, and the runner compares the verdict and what it is about.
- Candidates: partly. `TopG1/auto[m.leaf.t]`: yes, 4mm, 5mm (5 mm is the only value meeting the `==` exactly). `TopG1off`, `TopG1guarded`: yes (nothing is tried). `TopG3`: no: other reason (a failure before any trial).
- Existing entry: related, `unknowns/absent-sub-unknown-left-out-of-solve` (one level) and `instances-and-arguments/argument-to-absent-parameter-violates-arguments-verdict` (an argument to an absent parameter, one level).
- Parse: `58-claim-through-a-guarded-sub.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `58-claim-through-a-guarded-sub-nodots.ri`, exit 0 (both re-parsed after the plain-value roots moved out). The guarded assignment at one level parses today: `58-claim-through-a-guarded-sub-onelevel-guard.ri`, the same definitions with `t = auto where on` and `t = 5mm where on` in a sub's braces, exit 0, and `58-claim-through-a-guarded-sub-guard-probe.ri` (`sub l : Leaf { t = auto where has_leaf }`), exit 0; so `leaf.t = auto where has_leaf` fails today on the dotted path only. No `ERROR` or `MISSING` node in any tree that exited 0.

### claimed-and-unclaimed-instances-share-only-when-identical

- Tests: a claimed and an unclaimed `Mid` differ in content and do not share; two claims are two unknowns; two identical unclaimed instances share one solve.
- From: seat design-claim, section 8 (`Root8`); the plan's section 10, scenario P1.
- Rests on: PROPOSED. The plan's section 10, scenario P1, and leaf ψ₃ (12.2): an instance given a path argument differs in content from one that is not, so a claimed and an unclaimed `Mid` do not share a result; two claims are two unknowns, each its writer's (leaf ψ₄); two `Mid`s given the same path argument still share. The language specification's 2.9: "one unknown per instance of the declaration". The objectives rulings, question 1's option: "Kept: ... identical parts share a solve".
- Basis: PROPOSED (the sharing). FOLLOWS (the values: least and greatest of 2·`t` over 3 mm to 9 mm; the midpoint; two `==`).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search, path-argument, claim

```ri
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid   { sub leaf : Leaf }
structure def TopA  { sub m : Mid { leaf.t = auto }   minimize self.m.leaf.mass }
structure def TopB  { sub m : Mid { leaf.t = auto }   maximize self.m.leaf.mass }
structure def Plain { sub m : Mid }
structure def Two   { sub m1 : Mid { leaf.t = auto }   sub m2 : Mid { leaf.t = auto }
                      constraint self.m1.leaf.t == 4mm   constraint self.m2.leaf.t == 8mm }
structure def Root8 { sub a : TopA   sub b : TopB   sub c : Plain   sub d : Plain   sub e : Two }
```

| Path | Expect |
|---|---|
| Root8.a.m.leaf.t | 3 mm (decided, `Root8.a`'s unknown; settled by `minimize self.m.leaf.mass`, rank 0) |
| Root8.b.m.leaf.t | 9 mm (decided, `Root8.b`'s unknown; settled by `maximize self.m.leaf.mass`, rank 0) |
| Root8.c.m.leaf.t, Root8.d.m.leaf.t | 6 mm each (decided, each by its leaf's own solve; settled by the default, stretch 3 mm to 9 mm) |
| Root8.c.m, Root8.d.m | identical: one solve answers both |
| Root8.a.m, Root8.c.m | not identical: the claimed `Mid` carries the argument down, so the two do not share |
| Root8.e.m1.leaf.t, Root8.e.m2.leaf.t | 4 mm and 8 mm (decided, two unknowns of `Root8.e`; settled: pinned) |

- Candidates: partly. `e`: yes, `Root8.e/auto[m1.leaf.t]`: 3mm, 4mm; `Root8.e/auto[m2.leaf.t]`: 7mm, 8mm. `a`, `b`: no: real-valued (objectives at bounds). `c`, `d`: yes, by halving [GATE θ₁, point 19]: 2mm, 3mm, 6mm, 9mm, 10mm. How the runner pins "one solve answers both" is leaf α₂'s form to choose.
- Existing entry: none.
- Parse: `59-claimed-and-unclaimed-instances-share-only-when-identical.ri` exit 1, does not parse until leaf ψ₂ lands (the path form, ruled 2026-12-15); the same with the dotted assignments removed, `59-claimed-and-unclaimed-instances-share-only-when-identical-nodots.ri`, exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### call-form-claim-by-path-does-not-parse

- Tests: a claim by path in a constructor call's argument (`Mid(leaf.t: auto)`) does not parse; at depth one the call form claims as today; a part that holds its child in a `let` keeps the child's decisions.
- From: seat design-claim, section 4 (`TopV1`; and the depth-one form of the language specification's 2.9); specification 2.8, "What a path names".
- Rests on: the amendment rulings, 2026-12-15, "Later, with a task (Recommended)". The option: "Not accepted yet. A task is filed that waits on the claim leaf and holds this question. A value one level down works today (`Leaf(t: auto)`). Every design that can be written both as a sub and as a value still answers the same; a claim deeper than one level can be written only as a sub for now." Shown: "`let v = Mid(leaf.t: auto)` does not parse (for now)". The task is the decision task the amendment files for the call form (the plan's section 11; specification 2.8, "What a path names", and Part 6, "A claim in a call's arguments"). The grammar's `named_argument` takes one identifier as its name, and neither #8061 nor leaf ψ₂ widens it (seat design-claim, finding F5). `TopV0`: the language specification's 2.9 (`let d = Plate(t: auto)` is the holder's unknown) and the corpus entry `unknowns/auto-in-constructor-argument-is-holders-unknown`.
- Basis: RULED (`TopV1`, as shown). FOLLOWS (`TopV0`: `TopV0`'s unknown; `Leaf`'s bounds count; `minimize 2·t`, 3 mm).
- Files: two. `TopV1` does not parse; `TopV0` compiles today.
- Needs: `TopV1`: none of the plan's words (the second output refuses it today). `TopV0`: counts, measure, reference, objective, solve-report, real-search

```ri
// file call-form-claim-by-path-does-not-parse
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid   { sub leaf : Leaf }
structure def TopV1 { let v = Mid(leaf.t: auto)   minimize v.leaf.mass }

// file call-form-claim-by-path-does-not-parse-depth-one
structure def Leaf  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def TopV0 { let p = Leaf(t: auto)   minimize p.mass }
```

| Path | Expect |
|---|---|
| (file `TopV1`) | does not parse: the second output refuses it (`NotParsed`) |
| TopV0.p/made[0].t | 3 mm (decided, `TopV0`'s unknown; settled by `minimize p.mass`, rank 0); with the searches, within the tolerance the search states |

- Under the options not picked: "Now": `TopV1` parses and answers 3 mm, `TopV1`'s unknown. "Never": as "later", with no task.
- Candidates: partly. `TopV1`: no: other reason (it does not parse). `TopV0`: no: real-valued (`minimize` at a bound); illustrative 3mm, 6mm, 9mm.
- Existing entry: related, `unknowns/auto-in-constructor-argument-is-holders-unknown` (depth one).
- Parse: `60-call-form-claim-by-path-does-not-parse.ri` exit 1, does not parse: a call's named argument takes one identifier as its name, and leaf ψ₂ does not widen it (the call form waits on the decision task the amendment files for it); the same with the dotted argument removed, `60-call-form-claim-by-path-does-not-parse-nodots.ri`, exit 0; `60-call-form-claim-by-path-does-not-parse-depth-one.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0. The runner has no row form for a source the second output refuses; leaf α₂ adds one or carries `TopV1` as a parse fixture.

## Part 7. The order of objectives

Models of this sitting carried elsewhere: model 4 and model 6 of question 2b are `user-objective-ranks-before-the-used-parts-own` (Part 2); model 5 of 2c is `default-settles-an-unknown-no-objective-reads` (Part 2); model 9 of 2c is the root `S11` of `plain-auto-with-equal-best-values-not-unique` (Part 2); the scaled sum and the product are `FrameScaled` and `FrameProd` of `objective-term-links-only-what-it-reads` (Part 2); an unknown passed as an expression is `AsmExpr` of `use-site-objective-through-a-let` (Part 2).

"Writer" and "rank" are specification 2.2, "Writer" and "Rank" (PROPOSED): an objective's writer is the instance of the definition whose text holds its line (a braces line's writer is the instance that wrote the braces); a term's rank is the number of writers of terms the part uses that its own writer is inside.

### part-objective-steers-a-taken-unknown-through-its-own-answer

- Tests: a part's objective is used for an unknown its user took, through the part's own answer, by any route, so writing the `auto` at the use site changes no answer by itself.
- From: the objectives sheet, 2a, models A (`Plate` in `AsmP`) and B (`Beam` in `Asm2`).
- Rests on: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)": "An objective inside the owner is used for every unknown of the owner that can affect it, by any route, exactly as a constraint inside counts. Writing an `auto` at the use site then changes no answer by itself. ... in model B the beam's `minimize k` chooses `len` = 10 mm." Shown: "`Plate` with `minimize t + 2 * w` used as `sub p : Plate { t = auto }`: `t` = 9 mm and `w` = 3 mm, as `Plate` alone; `Beam` with `k >= len / 2`, `k <= len`, `minimize k`, under `len` from 10 mm to 100 mm: `len` = 10 mm and `k` = 5 mm".
- Basis: RULED. Traces (seat catalogue-tracer, Part 3, N4): `AsmP`: `p`'s solve given `t` takes `w` = 12 mm − `t`; the objective `t + 2·w` = 24 − `t`, least at `t` = 9 mm. `Asm2`: `a`'s solve takes `k` = `len` / 2; `minimize k` rises with `len`: 10 mm. `Plate` alone (not a root here) gives the same 9 mm and 3 mm.
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def Plate { param t : Length = auto   param w : Length = auto
                      constraint t >= 3mm   constraint t <= 9mm   constraint w >= 1mm   constraint w <= 9mm
                      constraint w >= 12mm - t
                      minimize t + 2 * w }
structure def AsmP  { sub p : Plate { t = auto } }
structure def BeamB { param len : Length   param k : Length = auto
                      constraint k >= len / 2   constraint k <= len   minimize k }
structure def Asm2  { sub a : BeamB { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| AsmP.p.t | 9 mm (decided, `AsmP`'s unknown; settled by `Plate`'s `minimize t + 2 * w`, rank 0, both terms used, the term `2 * w` through `p`'s answer); with the searches, within the tolerance the search states |
| AsmP.p.w | 3 mm (decided, by `p`'s own solve); with the searches, within the tolerance the search states |
| Asm2.a.len | 10 mm (decided; settled by `BeamB`'s `minimize k`, rank 0); with the searches, within the tolerance the search states |
| Asm2.a.k | 5 mm (decided, by `a`'s own solve); with the searches, within the tolerance the search states |

- Under the option not picked (2a, "By direct reading only"): `AsmP` `t` = 3 mm, `w` = 9 mm (value 21); `Asm2` `k` = `len` / 2 with `len` by the default, 55 mm (the objectives sheet, 2a table).
- Candidates: no: real-valued. Illustrative `AsmP/auto[p.t]`: 3mm, 6mm, 9mm; `Asm2/auto[a.len]`: 10mm, 55mm, 100mm.
- Existing entry: none.
- Parse: `61-part-objective-steers-a-taken-unknown-through-its-own-answer.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### braces-objective-ranks-as-its-writers

- Tests: an objective in a sub's braces is a member of the sub, so it chooses the sub's own unknown, and it ranks as its writer's, before the sub's own objective; on an unknown its writer claimed, it is of one rank with the writer's own line.
- From: the objectives sheet, 2b, model 8 (`Asm8`); seat design-order, section 5, its first model, the critic's B9 (`AsmB9`).
- Rests on: objectives rulings, 2b, 2026-12-13, "User before used (Recommended)": "an objective in a sub's braces counts as its writer's". Shown: "`sub p : Plate { maximize t }` over `Plate`'s `minimize t`: 9 mm". He was told: within one rank "a `minimize` beside a `maximize` ... on one part is an error naming both", which the amendment rulings, 2026-12-15, "Only a real conflict (Recommended)". The option: "A rank leaves the candidates that are best for every objective in it at once. It is an error only if there is none; then the unknowns still open have no value, naming both lines. An objective that cannot be evaluated (your smaller point 2) is treated alike: it takes a value only from an unknown still open when its turn comes.", narrowed to a real conflict. `AsmB9`'s form, a reason on the unknown: the plan's decision D16 and 5.8; specification 2.2, "A rank that cannot compare".
- Basis: RULED (`Asm8`). FOLLOWS (`AsmB9`'s answer, from "Only a real conflict" of 2026-12-15, and the same under every option put with it: `t` has no value naming both; the reason's name is the plan's, 5.8 and decision D16). Traces (seat design-order, section 5): `Asm8`: `t` is `p`'s; the braces `maximize t` (writer `Asm8`, outside `p`) comes before `PlateOwn`'s `minimize t`: 9 mm. `AsmB9`: `t` is `AsmB9`'s; both lines' writer is `AsmB9`: one rank; best for `minimize` 3 mm, for `maximize` 9 mm; none best for both.
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def PlateOwn  { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def Asm8      { sub p : PlateOwn { maximize t } }
structure def PlateBare { param t : Length   constraint t >= 3mm   constraint t <= 9mm }
structure def AsmB9     { sub p : PlateBare { t = auto   maximize t }   minimize self.p.t }
```

| Path | Expect |
|---|---|
| Asm8.p.t | 9 mm (decided; settled by `maximize t` in the braces of `p`, rank 0); with the searches, within the tolerance the search states |
| Asm8.p, ranks of the part {`t`} | rank 0: `maximize t`, writer `Asm8`, in the braces of `p`, narrowed; rank 1: `minimize t`, writer `Asm8.p`, not reached |
| Asm8, compile | no error and no warning: the braces line is inside `p` and chooses `p`'s own `t` (specification 2.2, "Writer") |
| AsmB9.p.t | value undefined (objectives conflict: rank 0 holds `maximize t` in the braces of `p` and `minimize self.p.t`, both written by `AsmB9`, and no candidate is best for both) |
| AsmB9, `check` | fails |

- Under the options not picked (2b): "Used before user": `Asm8` 3 mm; "Refused": an error; "Added": `t − t`, flat, so the default or not unique (the objectives sheet, 2b table). For `AsmB9`, the critic's other readings (seat design-order, section 5; seat catalogue-tracer, Part 4, D7): the braces line below the owner's, 3 mm; above it, 9 mm (`t` is `AsmB9`'s, from 3 mm to 9 mm: `minimize` first gives 3 mm, `maximize` first gives 9 mm).
- Candidates: partly. `Asm8`: no: real-valued (`maximize` at a bound); illustrative 3mm, 9mm. `AsmB9`: yes, `AsmB9/auto[p.t]`: 3mm, 6mm, 9mm (3 mm is best for one line and 9 mm for the other, visible in the source).
- Existing entry: none. Compile in doubt for `AsmB9`: the old compiler's `entity.rs::check_objective_conflict` refuses a `minimize` beside a `maximize` over distinct expressions in one definition, and whether the second output forwards it is leaf ζ's to check (seat design-order, section 7).
- Parse: `62-braces-objective-ranks-as-its-writers.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-order-follows-belonging

- Tests: down a chain of definitions the user's objective comes before the used part's; an instance an argument expression makes belongs to the expression's writer, so its objective is not used for the receiving sub's own unknown; a sub and a structure value answer the same.
- From: seat design-order, section 1 (the chain `LeafC`/`MidC`/`TopC`; the `Flange` model, the critic's B2; sub and value).
- Rests on: objectives rulings, 2b, 2026-12-13, "User before used (Recommended)"; the ruling of 2026-12-09, "The writer's: 4 mm (Recommended)": "An instance made by any expression written in braces ... belongs to the writer, by where its text is"; 2a: an objective is used only where it is "inside the owner"; the ruling of 2026-12-01 that a sub and a structure value answer the same. Specification 2.2, "Before". `RigO`: GATE θ₁, specification 2.2, "Before" (PROPOSED): "a part made by an argument written in braces stands beside the sub that receives it, and its objective is not used for that sub's own unknowns, as its constraints do not count for them" (Part 5, point 23).
- Basis: FOLLOWS (`TopC`, `AsmS`, `AsmV`). GATE [GATE θ₁, point 23] (`RigO`). Traces (seat design-order, section 1): `TopC`: `g` is `TopC`'s; `MidC`'s `maximize g` (writer `TopC.m`) before `LeafC`'s `minimize t` (writer `TopC.m.leaf`, inside `m`): 9 mm. `RigO`: `shaft_d` is `m`'s; the flange belongs to `RigO` and is not inside `m`, so its `minimize d` is not used; no objective reads `shaft_d`: the default, (4 + 10) / 2 = 7 mm. `AsmS`, `AsmV`: both plates belong to the assembly, `t` is the assembly's, `minimize t`: 3 mm.
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def LeafC { param t : Length   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def MidC  { param g : Length   sub leaf : LeafC { t = g }   maximize g }
structure def TopC  { sub m : MidC { g = auto } }

structure def FlangeO { param d : Length   constraint d >= 1mm   minimize d }
structure def MotorO  { param shaft_d : Length = auto   constraint shaft_d >= 4mm   constraint shaft_d <= 10mm   param mount : FlangeO }
structure def RigO    { sub m : MotorO { mount = FlangeO(d: shaft_d) } }

structure def PlateS { param t : Length   constraint t >= 3mm   constraint t <= 9mm   minimize t }
structure def AsmS   { sub p : PlateS { t = auto } }
structure def AsmV   { let v = PlateS(t: auto) }
```

| Path | Expect |
|---|---|
| TopC.m.g | 9 mm (decided; settled by `MidC`'s `maximize g`, rank 0); with the searches, within the tolerance the search states |
| TopC, ranks of the part {`m.g`} | rank 0: `maximize g`, writer `TopC.m`, narrowed; rank 1: `minimize t`, writer `TopC.m.leaf`, not reached |
| RigO.m.shaft_d | 7 mm (decided, by `m`'s own solve; settled by the default, stretch 4 mm to 10 mm) [GATE θ₁, point 23]; with the searches, within the tolerance the search states |
| RigO.m, ranks of the part {`shaft_d`} | none: the flange's `minimize d` is not inside `m` [GATE θ₁, point 23] |
| AsmS.p.t | 3 mm (decided; settled by `PlateS`'s `minimize t`, rank 0); with the searches, within the tolerance the search states |
| AsmV.v/made[0].t | 3 mm, as `AsmS.p.t` |

- Under the other reading of `[GATE θ₁, point 23]` (reading "user" by path, so the flange made in `m`'s braces counts as inside `m`): the flange's `minimize d` is used for `shaft_d`; `d` = `shaft_d`, so it is least at the low end of 4 mm to 10 mm: `shaft_d` = 4 mm, settled by `minimize d`, rank 0 (seat design-order, section 1; seat catalogue-tracer, Part 4, D5). Under the other readings of `TopC`: ranking it by "two levels" (the owner's own lines, then everything below at one rank): `MidC`'s `maximize` beside `LeafC`'s `minimize`, a conflict; not offered, as it reverses 2b.
- Candidates: partly. `TopC`, `AsmS`, `AsmV`: no: real-valued (objectives at bounds); illustrative 3mm, 6mm, 9mm. `RigO.m.shaft_d` (`m`'s own unknown): yes, by halving [GATE θ₁, point 19]: 3mm, 4mm, 7mm, 10mm, 11mm.
- Existing entry: none. Close to this catalogue's `solve-braces/instance-made-in-braces-belongs-to-writer` (the same shape with a constraint, 4 mm).
- Parse: `63-objective-order-follows-belonging.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0. What the result says of the flange's objective, which no solve uses, is open (seat design-order, section "Not settled", item 4): by the words of specification 2.8, "The reports", it raises neither E1 nor W1, since `m` is not below the flange's instance.

### pass-through-wrapper-adds-no-rank

- Tests: wrapping one of two parts of one rank in a definition that writes no objective does not change its rank, so the parts' objectives are still added.
- From: seat design-order, section 2 (`AsmR`, `AsmW`); the critic's A10; specification 2.2, "Rank".
- Rests on: GATE θ₁, specification 2.2, "Rank" (PROPOSED): "a term's rank is the number of writers, of terms the part uses, that its own writer is inside. An instance that writes no used objective adds no rank, so wrapping a part in a definition that adds nothing changes no answer". Within one rank, terms of one sense and one dimension are added (specification 2.2, "Within a rank": ruled as shown in one definition, PROPOSED across writers). That a rank then leaves what is best for each such sum, and not for each objective taken alone, is GATE θ₁, specification 2.2, "Within a rank" (PROPOSED): the amendment rulings, 2026-12-15, "Only a real conflict (Recommended)", say "A rank leaves the candidates that are best for every objective in it at once", and the specification reads "objective" there as a rank's sum, with what Leo was told on 2026-12-13, that objectives of one sense in one rank are added (Part 5, point 22). Specification 2.2, "Rank", and Part 5, points 15 and 22.
- Basis: GATE [GATE θ₁, point 22] (`AsmR`: two writers' objectives of one sense in one rank). GATE [GATE θ₁, point 15] and [GATE θ₁, point 22] (`AsmW`). Traces (seat design-order, section 2): `AsmR`: both walls' lines (writers `AsmR.a`, `AsmR.b`) are of rank 0, added: 2·`a.t` + 3·`b.t`; with `a.t` + `b.t` ≥ 14 and each from 3 mm to 9 mm, the sum is least on the limit, `b.t` = 14 − `a.t`, where it is 2·`a.t` + 3·(14 − `a.t`) = 42 − `a.t`, least at the largest `a.t`, 9: (9, 5), value 33 (at (5, 9) it is 10 + 27 = 37). `AsmW`: `Cover` writes nothing, so `c.w`'s line is also of rank 0: the same sum over (`a.t`, `c.th`), (9, 5).
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def WallR { param rho : Real   param t : Length   constraint t >= 3mm   constraint t <= 9mm   minimize t * rho }
structure def AsmR  { sub a : WallR { rho = 2   t = auto }   sub b : WallR { rho = 3   t = auto }
                      constraint self.a.t + self.b.t >= 14mm }
structure def Cover { param th : Length   sub w : WallR { rho = 3   t = th } }
structure def AsmW  { sub a : WallR { rho = 2   t = auto }   sub c : Cover { th = auto }
                      constraint self.a.t + self.c.th >= 14mm }
```

| Path | Expect |
|---|---|
| AsmR.a.t | 9 mm (decided; settled by the sum of `AsmR.a`'s and `AsmR.b`'s `minimize t * rho`, rank 0) [GATE θ₁, point 22]; with the searches, within the tolerance the search states |
| AsmR.b.t | 5 mm (decided; the same) [GATE θ₁, point 22]; with the searches, within the tolerance the search states |
| AsmW.a.t | 9 mm (decided; settled by the sum of `AsmW.a`'s and `AsmW.c.w`'s lines, rank 0) [GATE θ₁, point 15] [GATE θ₁, point 22]; with the searches, within the tolerance the search states |
| AsmW.c.th | 5 mm (decided; the same) [GATE θ₁, point 15] [GATE θ₁, point 22]; with the searches, within the tolerance the search states |
| AsmW, ranks of the part {`a.t`, `c.th`} | rank 0: `minimize t * rho`, writer `AsmW.a`, and `minimize t * rho`, writer `AsmW.c.w`, narrowed [GATE θ₁, point 15] [GATE θ₁, point 22] |

- Under the other reading of `[GATE θ₁, point 15]` (rank by depth): `AsmW`'s `a` line (depth 1) before `c.w`'s (depth 2): `a.t` = 5 mm (as low as the limit allows with `th` ≤ 9 mm), `c.th` = 9 mm, value 37; the wrapper moves the design with no report. `AsmR` is the same under both.
- Under the other reading of `[GATE θ₁, point 22]` (the letter of the option of 2026-12-15, "Only a real conflict": each objective of the rank taken alone): `minimize 2 * a.t` alone takes the least `a.t` the limit allows, 5 mm, which needs `b.t` = 9 mm: (5, 9); `minimize 3 * b.t` alone takes `b.t` = 5 mm, which needs `a.t` = 9 mm: (9, 5). No candidate is best for both, so `AsmR.a.t` and `AsmR.b.t` each have no value, "objectives conflict", naming both lines and rank 0. `AsmW` the same with `c.th` for `b.t`, its two lines sharing rank 0 as point 15 proposes.
- Candidates: no: real-valued. Illustrative `AsmR/auto[a.t]`, `AsmW/auto[a.t]`: 5mm, 9mm; `AsmR/auto[b.t]`, `AsmW/auto[c.th]`: 5mm, 9mm.
- Existing entry: none.
- Parse: `64-pass-through-wrapper-adds-no-rank.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### two-parts-of-opposite-sense-in-one-rank

- Tests: two used parts' objectives of opposite sense in one rank conflict only where no candidate left is best for both: the user's own objective can leave a candidate that is best for both; without it, both unknowns have no value, the reason naming both.
- From: seat design-order, section 2 (the `Beam`/`Peg` model) and its question 3; specification 2.2, "Within a rank".
- Rests on: the amendment rulings, 2026-12-15, "Only a real conflict (Recommended)". The option: "A rank leaves the candidates that are best for every objective in it at once. It is an error only if there is none; then the unknowns still open have no value, naming both lines. An objective that cannot be evaluated (your smaller point 2) is treated alike: it takes a value only from an unknown still open when its turn comes." Shown: "`Asm` over a `Beam` (`minimize len`, 10 mm to 100 mm) and a `Peg` (`maximize h`, 0 mm to 50 mm), both claimed, `constraint self.p.h <= self.a.len`, and `Asm`'s own `maximize self.p.h`: `h` = 50 mm, `len` = 50 mm. Without `Asm`'s own objective: `h` and `len` have no value, naming `minimize len` and `maximize h`." This changes the sentence Leo was told with 2b ("a `minimize` beside a `maximize` ... on one part is an error naming both"); the question said so. Specification 2.2, "Within a rank" and "A rank that cannot compare".
- Basis: RULED (as shown: `AsmBP` 50 mm and 50 mm; `AsmBPBare` no value for either, naming both lines). FOLLOWS (the ranks row and `check`). Traces (seat design-order, section 2): `AsmBP`: rank 0 `maximize self.p.h` gives `h` = 50 mm for every `len` from 50 mm to 100 mm; rank 1 holds `BeamL`'s `minimize len` and `Peg`'s `maximize h`; (50, 50) is best for both. `AsmBPBare`: rank 0 holds both; `minimize len` alone takes `len` = 10 mm, so `h` ≤ 10 mm; `maximize h` alone takes `h` = 50 mm, so `len` ≥ 50 mm; no candidate is best for both.
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def BeamL { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def Peg   { param h : Length     constraint h >= 0mm      constraint h <= 50mm      maximize h }
structure def AsmBP     { sub a : BeamL { len = auto }   sub p : Peg { h = auto }
                          constraint self.p.h <= self.a.len
                          maximize self.p.h }
structure def AsmBPBare { sub a : BeamL { len = auto }   sub p : Peg { h = auto }
                          constraint self.p.h <= self.a.len }
```

| Path | Expect |
|---|---|
| AsmBP.p.h | 50 mm (decided; settled by `maximize self.p.h`, rank 0); with the searches, within the tolerance the search states |
| AsmBP.a.len | 50 mm (decided; settled by rank 1, where (50, 50) is best for both lines); with the searches, within the tolerance the search states |
| AsmBP, ranks of the part {`a.len`, `p.h`} | rank 0: `maximize self.p.h`, writer `AsmBP`, narrowed; rank 1: `minimize len`, writer `AsmBP.a`, and `maximize h`, writer `AsmBP.p`, narrowed |
| AsmBPBare.a.len, AsmBPBare.p.h | each value undefined (objectives conflict: rank 0 holds `BeamL`'s `minimize len` and `Peg`'s `maximize h`, and no candidate is best for both) |
| AsmBPBare, `check` | fails |

- Under the options not picked: "Only with a choice left": `AsmBP` `h` = 50 mm and `len` no value, naming both lines of rank 1; `AsmBPBare` both no value, naming both. "Always, as you were told" (static): both roots, both unknowns no value, naming both, and nothing `AsmBP`'s author can write removes it (seat design-order, section 2 table).
- Candidates: no: real-valued. Illustrative `AsmBP/auto[a.len]`: 10mm, 50mm, 100mm; `AsmBP/auto[p.h]`: 10mm, 50mm.
- Existing entry: none.
- Parse: `65-two-parts-of-opposite-sense-in-one-rank.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### equally-good-is-exact-between-ranks

- Tests: a later rank chooses only among candidates with exactly the same value of the earlier rank's objective, so an almost flat first objective still decides, and rescaling it changes nothing.
- From: seat design-order, section 3 and its question 1 (the tilted model, the critic's B1); seat catalogue-tracer, Part 4, D4.
- Rests on: the amendment rulings, 2026-12-15, "Exact (Recommended)". The option: "A later objective chooses only among candidates with the same value of the earlier one. The solve's tolerance is of its unknowns' values (1 micrometre for a length), never of an objective's value. Rewriting an objective without changing its order changes no answer. A search can test that two candidates are equal and cannot prove it." Shown: this model, "`len` = 100 mm, `y` = 50.0001 mm; written `maximize 1000 * y`, the same." The option Leo picked on 2b said "'equally good' is judged within the solve's stated tolerance", without saying of what; this ruling says. Specification 2.2, "Between ranks".
- Basis: RULED (as shown: `AsmTilt` 100 mm and 50.0001 mm; `AsmTiltK`, written `maximize 1000 * y`, the same). Traces (seat design-order, section 3): the largest `y` is 50 mm + `len` / 1 000 000: 50.00001 mm at `len` = 10 mm, 50.0001 mm at `len` = 100 mm; it rises with `len`, so the one best candidate at rank 0 is `len` = 100 mm. `maximize 1000 * y` orders the candidates the same way.
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def BeamL    { param len : Length   constraint len >= 10mm   constraint len <= 100mm   minimize len }
structure def AsmTilt  { sub a : BeamL { len = auto }   let y : Length = auto
                         constraint y >= 0mm   constraint y <= 50mm + self.a.len / 1000000   maximize y }
structure def AsmTiltK { sub a : BeamL { len = auto }   let y : Length = auto
                         constraint y >= 0mm   constraint y <= 50mm + self.a.len / 1000000   maximize 1000 * y }
```

| Path | Expect |
|---|---|
| AsmTilt.a.len | 100 mm (decided; settled by `maximize y`, rank 0); with the searches, within the tolerance the search states |
| AsmTilt.y | 50.0001 mm (decided; settled by `maximize y`, rank 0); with the searches, within the tolerance the search states (which cannot tell it from 50.00001 mm) |
| AsmTiltK.a.len | 100 mm, as `AsmTilt.a.len` |

- Under the option not picked ("Within a tolerance of the value", shown: "`len` = 10 mm; 99 mm when written `maximize 1000 * y`"; equal within 1 µm of the objective's value): every `len` gives a `y` within 0.09 µm of the best, so `BeamL`'s `minimize len` takes over: `AsmTilt.a.len` = 10 mm, 90 mm from the lean's answer; `AsmTiltK.a.len` = 99 mm (the value is 1000 times larger and the tolerance still 1 µm: 50 + `len` / 10⁶ ≥ 50.0001 − 10⁻⁶ gives `len` ≥ 99).
- Candidates: no: real-valued. Illustrative `AsmTilt/auto[a.len]`: 10mm, 99mm, 100mm.
- Existing entry: none.
- Parse: `66-equally-good-is-exact-between-ranks.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-that-ties-claimed-unknowns-leaves-each-not-unique

- Tests: an objective that reads each of several claimed unknowns directly and leaves them tied makes each not unique; the default takes no part, whatever the parts' bounds.
- From: the objectives sheet, 2c, model 7 (`AsmRibs`), with the third rib's upper bound raised to 40 mm (`AsmWeb`, the sheet's "Everything left" cell).
- Rests on: objectives rulings, 2c, 2026-12-14, "Only what no objective reads (Recommended)": "Where an objective reads an unknown and leaves it tied, the unknown is not unique and two values are shown." Shown: "three identical ribs, each claimed, under one limit and one mass objective: each not unique".
- Basis: RULED (`AsmRibs`). FOLLOWS (`AsmWeb`). Traces (seat catalogue-tracer, Part 3, N7): the objective is 2·(`t1` + `t2` + `t3`); least at a sum of 21 mm, value 42 mm; every split of 21 mm within the ribs' ranges is equally good ((7, 7, 7) and (10, 9, 2); for `AsmWeb` also (2, 2, 17)). Each `t` is read directly through the rib's `pub let mass`.
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search (the verdict over real numbers)

```ri
structure def Rib { param t : Length = auto   constraint t >= 2mm   constraint t <= 10mm   pub let mass = t * 2 }
structure def Web { param t : Length = auto   constraint t >= 2mm   constraint t <= 40mm   pub let mass = t * 2 }
structure def AsmRibs { sub r1 : Rib { t = auto }   sub r2 : Rib { t = auto }   sub r3 : Rib { t = auto }
                        constraint self.r1.t + self.r2.t + self.r3.t >= 21mm
                        minimize self.r1.mass + self.r2.mass + self.r3.mass }
structure def AsmWeb  { sub r1 : Rib { t = auto }   sub r2 : Rib { t = auto }   sub r3 : Web { t = auto }
                        constraint self.r1.t + self.r2.t + self.r3.t >= 21mm
                        minimize self.r1.mass + self.r2.mass + self.r3.mass }
```

| Path | Expect |
|---|---|
| AsmRibs.r1.t, AsmRibs.r2.t, AsmRibs.r3.t | each no value: not unique; two best candidates shown (which two is not pinned) |
| AsmWeb.r1.t, AsmWeb.r2.t, AsmWeb.r3.t | each no value: not unique; two best candidates shown |
| AsmRibs/constraint[0], AsmWeb/constraint[0] | undetermined (they read unknowns with no value) |

- Under the options not picked (2c): "Everything left": `AsmRibs` 7 mm each; `AsmWeb` 2, 2 and 17 mm under the default "by what fits" (6, 6 and 9 mm under "as written"). "Nothing": each not unique (the objectives sheet, 2c table).
- Candidates: yes. `AsmRibs/auto[r1.t]`, `[r2.t]`, `[r3.t]`, and `AsmWeb`'s three: 2mm, 7mm, 9mm, 10mm each. Several listed triples sum to exactly 21 mm ((7, 7, 7), (10, 9, 2), (2, 9, 10)), each of mass 42 mm, the least any fitting triple can have, which is visible in the source.
- Existing entry: none.
- Parse: `67-objective-that-ties-claimed-unknowns-leaves-each-not-unique.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-undetermined-takes-only-what-is-still-open

- Tests: an objective that cannot be evaluated takes a value away only from the unknowns of its part still open when its rank's turn comes: an unknown an earlier rank settled keeps its value, an open unknown it does not read loses its value too, and another part is untouched.
- From: seat design-order, section 6(b) (model 4 with `rate` missing; `Bracket` with `w` tied and `v` apart); the critic's B7.
- Rests on: the amendment rulings, 2026-12-15, "Only a real conflict (Recommended)". The option: "A rank leaves the candidates that are best for every objective in it at once. It is an error only if there is none; then the unknowns still open have no value, naming both lines. An objective that cannot be evaluated (your smaller point 2) is treated alike: it takes a value only from an unknown still open when its turn comes." Shown: "`minimize len * rate` with `rate` missing, after an objective that already settled `len` = 100 mm: `len` stays 100 mm, and the report says the objective could not be evaluated." This narrows smaller point 2 of 2026-12-15 ("the unknowns it reads have no value, with that reason") to the unknowns still open when the objective's turn comes; the question said so. Smaller point 2, 2026-12-15, "All six stand". Specification 2.2, "A rank that cannot compare".
- Basis: RULED (as shown: `AsmRate.a.len` stays 100 mm, and its rank 1 is reported undetermined). FOLLOWS (`AsmRate.y`; `BracketW.t`: smaller point 2's example, `minimize t * load` with `load` missing, on a model with two more unknowns that was not shown; `BracketW.w`, an open unknown the objective does not read; `BracketW.v`: another part, the default). Traces (seat design-order, section 6(b)): `AsmRate`: rank 0 `maximize y` leaves (100 mm, 100 mm) alone; rank 1's `minimize len * rate` cannot be evaluated, but nothing is open. `BracketW`: `w <= t` ties `w` to `t`; `minimize t * load` cannot be evaluated under any candidate; `t` and `w` are open; `v` is in another part, (2 + 8) / 2 = 5 mm.
- Needs: counts, gap-origins, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def BeamRate { param len : Length   param rate : Real   constraint len >= 10mm   constraint len <= 100mm   minimize len * rate }
structure def AsmRate  { param r : Real   sub a : BeamRate { len = auto   rate = self.r }   let y : Length = auto
                         constraint y >= 0mm   constraint y <= self.a.len   maximize y }

structure def BracketW { param load : Force   param t : Length = auto   param w : Length = auto   param v : Length = auto
                         constraint t >= 3mm   constraint t <= 12mm   constraint w >= 1mm   constraint w <= t
                         constraint v >= 2mm   constraint v <= 8mm
                         minimize t * load }
```

| Path | Expect |
|---|---|
| AsmRate.y | 100 mm (decided; settled by `maximize y`, rank 0); with the searches, within the tolerance the search states |
| AsmRate.a.len | 100 mm (decided; settled by `maximize y`, rank 0); with the searches, within the tolerance the search states |
| AsmRate, ranks of the part {`a.len`, `y`} | rank 0: `maximize y`, writer `AsmRate`, narrowed; rank 1: `minimize len * rate`, writer `AsmRate.a`, undetermined (cause `r`, which has no value) |
| BracketW.t | value undefined (objective undetermined: the term `t * load`, rank 0; cause `load`) |
| BracketW.w | value undefined (objective undetermined: the same) |
| BracketW.v | 5 mm (decided; settled by the default, stretch 2 mm to 8 mm); with the searches, within the tolerance the search states |

- Under the options not picked: "Only with a choice left" (it acts only when the rank's turn comes with more than one candidate left, seat design-order, section 3): as picked on both roots, since `AsmRate`'s rank 1 comes with one candidate left and `BracketW`'s rank 0 with many. "Always, as you were told" (the letter of smaller point 2): `AsmRate.a.len` has no value, with that reason, though rank 0 had settled it; what `y` answers is not stated by the letter. `BracketW.t` has no value; the letter names only the unknowns the objective reads, so what `w` answers is not stated by it (seat design-order, section 6(b)).
- Candidates: partly. `AsmRate`: no: real-valued (objectives at bounds). `BracketW.t`, `BracketW.w`: yes, `t`: 3mm, 12mm; `w`: 1mm, 3mm (every listed candidate that fits leaves the objective undefined, for a cause visible in the source). `BracketW.v`: yes, by halving [GATE θ₁, point 19]: 1mm, 2mm, 5mm, 8mm, 9mm.
- Existing entry: none.
- Parse: `68-objective-undetermined-takes-only-what-is-still-open.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### one-rank-with-two-senses-or-two-dimensions

- Tests: in one definition, a `minimize` beside a `maximize` over one unknown leaves it no value, the reason naming both; two objectives of two dimensions over tied unknowns conflict only where no candidate is best for both.
- From: the objectives rulings, 2b, the message ("within one rank ... a `minimize` beside a `maximize`, or two dimensions, on one part is an error naming both"); seat catalogue-tracer, Part 3, N22 (`Both`, `TwoDims`); `TwoDimsPull` is the amendment's, a variant whose two objectives pull apart.
- Rests on: the amendment rulings, 2026-12-15, "Only a real conflict (Recommended)" (quoted in `two-parts-of-opposite-sense-in-one-rank`), which changes the sentence Leo was told with 2b ("a `minimize` beside a `maximize`, or two dimensions, on one part is an error naming both"); specification 2.2, "Within a rank"; the form, a reason on the unknown and never a compile error or a failure: the plan's decision D16.
- Basis: FOLLOWS (every root, from "Only a real conflict": `Both`, the same under every option put with it; `TwoDims`, `TwoDimsPull`; none was shown). Traces: `Both`: best for `minimize x` is 0 mm, for `maximize x` 10 mm. `TwoDims`: `t` + `a` (in mm and rad) ≤ 8 ties them; `minimize t` alone takes `t` = 1 mm with any `a` from 0.1 rad to 1 rad; `minimize a` alone takes `a` = 0.1 rad with any `t` up to 7.9 mm; (1 mm, 0.1 rad) fits (1 + 0.1 ≤ 8) and is best for both, so no conflict. `TwoDimsPull`: `t` + `a` ≥ 5; `minimize t` alone takes `t` = 4 mm, which needs `a` = 1 rad; `minimize a` alone takes `a` = 0.1 rad, which needs `t` ≥ 4.9 mm; none is best for both. This departs from seat catalogue-tracer, Part 3, N22, which gave `TwoDims` an error under the reading Leo was told; "Only a real conflict" (2026-12-15) decides it.
- Needs: counts, measure, reference, objective, solve-report, real-search

```ri
structure def Both    { param x : Length = auto   constraint x >= 0mm   constraint x <= 10mm   minimize x   maximize x }
structure def TwoDims { param t : Length = auto   param a : Angle = auto
                        constraint t >= 1mm   constraint t <= 9mm   constraint a >= 0.1rad   constraint a <= 1rad
                        constraint t / 1mm + a / 1rad <= 8
                        minimize t   minimize a }
structure def TwoDimsPull { param t : Length = auto   param a : Angle = auto
                            constraint t >= 1mm   constraint t <= 9mm   constraint a >= 0.1rad   constraint a <= 1rad
                            constraint t / 1mm + a / 1rad >= 5
                            minimize t   minimize a }
```

| Path | Expect |
|---|---|
| Both.x | value undefined (objectives conflict: rank 0 holds `minimize x` and `maximize x`, and no candidate is best for both) |
| TwoDims.t | 1 mm (decided; settled by `minimize t`, rank 0, which with `minimize a` leaves one candidate best for both); with the searches, within the tolerance the search states |
| TwoDims.a | 0.1 rad (decided; the same); with the searches, within the tolerance the search states |
| TwoDimsPull.t, TwoDimsPull.a | each value undefined (objectives conflict: rank 0 holds `minimize t` and `minimize a`, of two dimensions, and no candidate is best for both) |

- Under the options not picked: "Only with a choice left" and "Always, as you were told": `TwoDims` too has no value for either unknown, naming both lines (the rank's turn comes with more than one candidate left); `Both` and `TwoDimsPull` the same as above.
- Candidates: yes. `Both.x`: 0mm, 5mm, 10mm. `TwoDims.t`: 1mm, 4mm; `TwoDims.a`: 0.1rad, 1rad. `TwoDimsPull.t`: 4mm, 4.9mm, 9mm; `TwoDimsPull.a`: 0.1rad, 1rad. On each list the best for each line is visible in the source, and the bounds the best values press on are listed.
- Existing entry: none. Compile in doubt: the old compiler raises `ObjectiveConflict` for a `minimize` beside a `maximize` over distinct expressions in one definition (not over the same expression, as `Both` writes) and `E_OBJECTIVE_MIXED_DIMENSION` for two dimensions in one definition (`TwoDims`, `TwoDimsPull`); whether the second output forwards them, and which leaf narrows them, is leaf ζ's to check (seat design-order, section 7).
- Parse: `69-one-rank-with-two-senses-or-two-dimensions.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

## Part 8. The reports

The words are specification 1, "Reads directly", and 2.8, "The reports": an objective **reads an unknown directly** if the unknown can affect it otherwise than through the answer of another solve; an unknown is **decided below** an objective if the objective reads it directly, its owner is an instance below the objective's instance, and no claim in the objective's own definition takes it; an objective **can choose** an unknown if it is inside the unknown's owner and the unknown can affect it. E1, W1 and E0 are raised by the second output and judged per definition and per objective line (the plan's decision D14 and leaf ψ₅); leaf ψ₅ builds them (word `decided-below`). Each root that must not compile, and each that warns, is a file of its own.

### objective-that-can-choose-nothing-is-a-compile-error

- Tests: an objective that reads directly only unknowns decided below, with no unknown it can choose and no open parameter, is a compile error naming each such unknown, the definition that decides it, and the line that would claim it, in the form its sub is written in; where no line can claim it, the message says so and what to change.
- From: the objectives sheet, question 1, model 1 as written (`Top`) and model 2 as written (`AsmWalls`); sitting Q4 (`Panel`, was a root of `container-objective-cannot-choose-child-own-unknown`); seat design-claim, section 6, cases (c) (`Top3`) and (d) (`Board`).
- Rests on: objectives rulings, question 1, 2026-12-13, "Claim by path (Recommended)": "An objective that can choose nothing is a compile error naming the lines to write." Shown: "without it the compile error "this objective can choose nothing: leaf.t is decided inside Leaf; to decide it here write sub m : Mid { leaf.t = auto }"". Smaller point 4, 2026-12-15: "One that can choose nothing is a compile error naming the lines to write, as in the option you picked." The exact condition and what the message names: specification 2.8, "The reports" (PROPOSED), and the plan's leaf ψ₅.
- Basis: RULED (`Top`, its text). FOLLOWS (`Panel`, `AsmWalls`). RULED (`Top3`'s message, as shown with "Later, with a task (Recommended)", 2026-12-15: "`let v = Mid()   minimize v.leaf.mass` is the compile error "v.leaf.t is decided inside Leaf; v is a value and a call takes no path yet; declare it as a sub to decide it here""; the call form waits on the decision task the amendment files for it). PROPOSED (`Board`, by specification 2.8, "The reports").
- Files: five, each a compile error.
- Needs: decided-below, counts

```ri
// file objective-that-can-choose-nothing-is-a-compile-error-top
structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid  { sub leaf : Leaf }
structure def Top  { sub m : Mid   minimize self.m.leaf.mass }

// file objective-that-can-choose-nothing-is-a-compile-error-panel
structure def Rivet { param n : Real = auto   constraint n >= 10   constraint n <= 100   pub let cost = 0.5 * n }
structure def Panel { sub r : Rivet   minimize self.r.cost }

// file objective-that-can-choose-nothing-is-a-compile-error-walls
structure def Wall { param rho : Real   param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * rho }
structure def AsmWalls { sub a : Wall { rho = 2 }   sub b : Wall { rho = 3 }
                         constraint self.a.t + self.b.t >= 14mm
                         minimize self.a.mass + self.b.mass }

// file objective-that-can-choose-nothing-is-a-compile-error-value
structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid  { sub leaf : Leaf }
structure def Top3 { let v = Mid()   minimize v.leaf.mass }

// file objective-that-can-choose-nothing-is-a-compile-error-pinned
structure def PegFit { param d : Length   param fit : Length = auto   constraint fit == d + 0.1mm   pub let area = fit * fit }
structure def Board  { sub p : PegFit { d = 5mm }   minimize self.p.area }
```

| Path | Expect |
|---|---|
| (file `Top`) | compile error: "this objective can choose nothing: leaf.t is decided inside Leaf; to decide it here write sub m : Mid { leaf.t = auto }" |
| (file `Panel`) | compile error naming `r.n`, decided inside `Rivet`, and the line `sub r : Rivet { n = auto }` |
| (file `AsmWalls`) | compile error naming `a.t` and `b.t`, decided inside `Wall`, and the lines `sub a : Wall { rho = 2   t = auto }` and `sub b : Wall { rho = 3   t = auto }` |
| (file `Top3`) | compile error: "v.leaf.t is decided inside Leaf; v is a value and a call takes no path yet; declare it as a sub to decide it here" (the line to write is `sub v : Mid { leaf.t = auto }`) |
| (file `Board`) | compile error naming `p.fit`, decided inside `PegFit`, and the line `sub p : PegFit { d = 5mm   fit = auto }`; with that line written the file compiles and `fit` is 5.1 mm (the `==` pins it: 5 + 0.1) |

- Under the options not picked (question 1): "Never deeper than one level": `Top` the same error, advising a parameter on `Mid`. "Handed down (inheritance)": `Top` 3 mm, decided by `leaf`; `AsmWalls` 3 mm and 3 mm, the limit violated. "Taken by reading": `Top` 3 mm, decided by `Top`; `AsmWalls` 3 mm and 3 mm unless the limit is also made to count (the objectives sheet, question 1 table). The frozen version answered `Panel` and `Top` with the failure "not built yet" naming task #11678, by the interim rule of 2026-12-09. Under the options not picked on the call form, 2026-12-15: "Now": `Top3`'s message advises `let v = Mid(leaf.t: auto)`; "Never": the same message as shown, with no task.
- Candidates: no: other reason (compile errors).
- Existing entry: none. `Top`'s and `Top3`'s advice is a line that parses only once leaf ψ₂ lands (seat catalogue-tracer, Part 4, D14); `Panel`'s, `AsmWalls`' and `Board`'s parse today.
- Parse: `70-objective-that-can-choose-nothing-is-a-compile-error-top.ri` exit 0; `70-objective-that-can-choose-nothing-is-a-compile-error-panel.ri` exit 0; `70-objective-that-can-choose-nothing-is-a-compile-error-walls.ri` exit 0; `70-objective-that-can-choose-nothing-is-a-compile-error-value.ri` exit 0; `70-objective-that-can-choose-nothing-is-a-compile-error-pinned.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-reading-an-unknown-decided-below-beside-its-own-warns

- Tests: an objective that reads directly an unknown decided below and has an unknown it can choose is a compile warning naming each such unknown and its claim line; the objective is used for what it can choose, and the unknown below is decided by its own part.
- From: seat design-claim, section 6, case (b) (`AsmOne`), the critic's A5 (`Panel2`, smaller point 4's own example) and case (e) (`TopE`, a read in a guard); specification Part 5, point 21, its one model (`AsmK2`, a beam that decides its own `k` between `len / 2` and `len`, under an assembly that claims `len` and minimises `a.k`; `AsmK2Both`, the same with `k` claimed too, is the amendment's control).
- Rests on: objectives rulings, smaller point 4, 2026-12-15, "All six stand": "One that reads an unknown decided below beside unknowns it can choose (`minimize self.r.cost * w`, where `w` is its own) is a warning naming the line." The exact condition: specification 2.8, "The reports" (PROPOSED); a guard is among what an objective reads directly (specification 1, "Reads directly", PROPOSED). `AsmK2`: GATE θ₁, specification Part 5, point 21: "By the conditions as written the objective reads `a.k`, decided below, and can choose `len`, so it warns, and it is used for `len` through the beam's answer". That it is used for `len`: objectives rulings, 2a, 2026-12-13, "Like a constraint (Recommended)".
- Basis: RULED (`Panel2`'s warning). FOLLOWS (`AsmOne`; the values of `Panel2`; `AsmK2Both`). PROPOSED (`TopE`: a read in a guard). GATE [GATE θ₁, point 21] (`AsmK2`: the warning and the values). Traces (seat design-claim, section 6): `AsmOne`: `b.t` is `Wall`'s, its default 6 mm; then `a.t` + 6 ≥ 14 gives `a.t` ≥ 8, and the term 2·`a.t` takes 8 mm; mass 2·8 + 3·6 = 34 (33 with both claimed). `Panel2`: `Rivet` decides `n` at the midpoint of 10 to 100, 55; the objective is 27.5·`w`, least at `w` = 1. `TopE`: `Leaf` decides 6 mm; 6 > 5, so the objective is present; `w` = 1 mm. `AsmK2`: `len` is `AsmK2`'s, written `auto` at the use site; `k` is `a`'s own, and the beam writes no objective, so under each trial of `len` the beam's default puts `k` at the midpoint of its stretch, `len` / 2 to `len`: (`len` / 2 + `len`) / 2 = 0.75·`len`. The objective reads `a.k`, owned by `a` below `AsmK2` and taken by no claim of `AsmK2`: decided below. `len` can affect it, through `a`'s answer, and `AsmK2` owns `len`: it can choose `len`. Both hold, so the warning. Used for `len` (2a), `minimize 0.75·len` over 10 mm to 100 mm is least at `len` = 10 mm, where `k` = 0.75 × 10 = 7.5 mm. `AsmK2Both`: `len` and `k` are both `AsmK2`'s; the beam's constraints count for them; the objective reads `k` directly and chooses it: least `k` with `k` ≥ `len` / 2 and `len` ≥ 10 mm is 10 / 2 = 5 mm, met only at `len` = 10 mm (`k` = 5 mm needs `len` ≤ 2·5 = 10 mm); nothing is decided below, so no warning.
- Files: five. Four with one warning each (`AsmOne`, `Panel2`, `TopE`, `AsmK2`); `AsmK2Both`, with none.
- Needs: decided-below, counts, measure, reference, objective, solve-report, real-search, default-search

```ri
// file objective-reading-an-unknown-decided-below-beside-its-own-warns-walls
structure def Wall { param rho : Real   param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * rho }
structure def AsmOne { sub a : Wall { rho = 2   t = auto }   sub b : Wall { rho = 3 }
                       constraint self.a.t + self.b.t >= 14mm
                       minimize self.a.mass + self.b.mass }

// file objective-reading-an-unknown-decided-below-beside-its-own-warns-rivet
structure def Rivet  { param n : Real = auto   constraint n >= 10   constraint n <= 100   pub let cost = 0.5 * n }
structure def Panel2 { sub r : Rivet   param w : Real = auto   constraint w >= 1   constraint w <= 2
                       minimize self.r.cost * w }

// file objective-reading-an-unknown-decided-below-beside-its-own-warns-guard
structure def Leaf { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }
structure def Mid  { sub leaf : Leaf }
structure def TopE { param w : Length = auto   constraint w >= 1mm   constraint w <= 9mm   sub m : Mid
                     minimize w where self.m.leaf.t > 5mm }

// file objective-reading-an-unknown-decided-below-beside-its-own-warns-beam
structure def BeamB { param len : Length   param k : Length = auto   constraint k >= len / 2   constraint k <= len }
structure def AsmK2 { sub a : BeamB { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm   minimize self.a.k }

// file objective-reading-an-unknown-decided-below-beside-its-own-warns-beam-claimed
structure def BeamB     { param len : Length   param k : Length = auto   constraint k >= len / 2   constraint k <= len }
structure def AsmK2Both { sub a : BeamB { len = auto   k = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm   minimize self.a.k }
```

| Path | Expect |
|---|---|
| (file `AsmOne`) | compile warning naming `b.t`, decided inside `Wall`, and the line `sub b : Wall { rho = 3   t = auto }` |
| AsmOne.a.t | 8 mm (decided; settled by `minimize self.a.mass + self.b.mass`, rank 0, its term `self.a.mass`); with the searches, within the tolerance the search states |
| AsmOne.b.t | 6 mm (decided, by `b`'s own solve; settled by the default, stretch 3 mm to 9 mm) |
| AsmOne/constraint[0] | satisfied (8 + 6 = 14) |
| (file `Panel2`) | compile warning naming the line `minimize self.r.cost * w`, `r.n` decided inside `Rivet`, and the line `sub r : Rivet { n = auto }` |
| Panel2.r.n | 55 (decided, by `r`'s own solve; settled by the default, stretch 10 to 100) |
| Panel2.w | 1 (decided; settled by `minimize self.r.cost * w`, rank 0); with the searches, within the tolerance the search states |
| (file `TopE`) | compile warning naming `m.leaf.t`, read in the guard of `minimize w`, decided inside `Leaf`, and the line `sub m : Mid { leaf.t = auto }` |
| TopE.m.leaf.t | 6 mm (decided, by the leaf's own solve; settled by the default) |
| TopE.w | 1 mm (decided; settled by `minimize w`, rank 0: the guard holds, 6 > 5); with the searches, within the tolerance the search states |
| (file `AsmK2`) | compile warning naming the line `minimize self.a.k`, `a.k` decided inside `BeamB`, and the line `sub a : BeamB { len = auto   k = auto }` [GATE θ₁, point 21] |
| AsmK2.a.len | 10 mm (decided; settled by `minimize self.a.k`, rank 0, through `a`'s answer) [GATE θ₁, point 21]; with the searches, within the tolerance the search states |
| AsmK2.a.k | 7.5 mm (decided, by `a`'s own solve; settled by the default, stretch 5 mm to 10 mm) [GATE θ₁, point 21]; with the searches, within the tolerance the search states |
| (file `AsmK2Both`), compile | no error and no warning |
| AsmK2Both.a.len | 10 mm (decided; settled by `minimize self.a.k`, rank 0); with the searches, within the tolerance the search states |
| AsmK2Both.a.k | 5 mm (decided; the same); with the searches, within the tolerance the search states |

- Under the options not picked (question 1): not stated for these models. With `b.t` claimed as well, `AsmOne` is `AsmClaimed` of Part 6: 9 mm and 5 mm, mass 33. A warning per term rather than per objective line (weighed in seat design-claim, section 6) would make `AsmOne` an error.
- Under another reading of `[GATE θ₁, point 21]` (not the specification's; built from the condition's words): if "can choose" needed the objective to read the unknown directly, `AsmK2`'s objective would read only `a.k`, decided below, and choose nothing: the compile error "can choose nothing" (E1), naming `a.k` and the line `sub a : BeamB { len = auto   k = auto }`, and no values. Under 2a's option not picked ("By direct reading only"), the objective would not be used for `len`, and `len` would be the default's: (10 + 100) / 2 = 55 mm, `k` = 0.75 × 55 = 41.25 mm.
- Candidates: partly. `AsmOne.a.t`, `Panel2.w`, `TopE.w`, `AsmK2/auto[a.len]`, and both of `AsmK2Both`: no: real-valued (objectives at bounds); illustrative `AsmK2/auto[a.len]`: 10mm, 55mm, 100mm. `AsmOne.b.t`, `TopE.m.leaf.t`: yes, by halving [GATE θ₁, point 19]: 2mm, 3mm, 6mm, 9mm, 10mm. `Panel2.r.n`: yes, by halving [GATE θ₁, point 19]: 5, 10, 55, 100, 105. `AsmK2.a.k` (the beam's default under each trial of `len`): by halving [GATE θ₁, point 19], 0mm, 7.5mm, 41.25mm, 75mm, 110mm, which brackets the stretch `len` / 2 to `len` under each of the illustrative `len` (5 to 10, 27.5 to 55, 50 to 100 mm: one listed value fits in each, and the verdict changes at most once between adjacent listed values).
- Existing entry: none. `TopE`'s advice is a line that parses only once leaf ψ₂ lands; `AsmK2`'s advice parses today (two names in one braces body, each at one level).
- Parse: `71-objective-reading-an-unknown-decided-below-beside-its-own-warns-walls.ri` exit 0; `71-objective-reading-an-unknown-decided-below-beside-its-own-warns-rivet.ri` exit 0; `71-objective-reading-an-unknown-decided-below-beside-its-own-warns-guard.ri` exit 0; `71-objective-reading-an-unknown-decided-below-beside-its-own-warns-beam.ri` exit 0; `71-objective-reading-an-unknown-decided-below-beside-its-own-warns-beam-claimed.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### objective-that-reads-no-unknown-is-a-compile-error

- Tests: an objective that reads no unknown anywhere is a compile error of the second output, as it is today of the old compiler.
- From: seat catalogue-tracer, Part 3, N21; seat design-claim, section 6 (E0) and section C, P7.
- Rests on: objectives rulings, smaller point 4, 2026-12-15, "All six stand": "One that reads no unknown anywhere stays the compile error it is today." The plan's leaf ψ₅: today's `E_OBJECTIVE_INERT` (`crates/reify-compiler/src/compile_builder/post_passes/inert_objective.rs::inert_objective_finding`), ported to the second output without the inheritance obligation, a claim by path counting among the uses that give a cell `auto`. Specification 2.8, "The reports".
- Basis: FOLLOWS (the point was put as a sentence; no model was shown with it).
- Today: the old compiler raises it; the second output does not forward it (seat design-claim, section C, P7).
- Needs: decided-below

```ri
structure def Inert { param a : Length = 3mm   minimize a }
```

| Path | Expect |
|---|---|
| (file) | compile error of the second output, code `ObjectiveInert`, naming `minimize a` and `a`: no use in the module gives `a` an `auto` |

- Under the options not picked: none offered.
- Candidates: no: other reason (a compile error).
- Existing entry: none.
- Parse: `72-objective-that-reads-no-unknown-is-a-compile-error.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### limit-that-holds-gives-no-hint

- Tests: a constraint that reads an unknown decided below only checks it; where it holds it says nothing, at compile time or in its report; where it is undetermined, its report names the unknown and its claim line.
- From: seat design-claim, section 7 (`Chk`); the plan's decision D20. The violated case is `AsmUnclaimed` of `two-walls-claimed-let-an-assembly-limit-count` (Part 6). `ChkU` is the amendment's, for "violated or undetermined".
- Rests on: the ruling of 2026-11-25 that a constraint outside the owner only checks; contract section 8: "its verdict names the unknown it could not reach". The plan's decision D20 (PLAN): "when it is violated or undetermined, its report names each unknown it reads directly that is decided below, and the line that would claim it; a constraint that holds says nothing, and nothing is raised at compile time." Specification 2.8, "A constraint that reads an unknown decided below".
- Basis: FOLLOWS (the values and verdicts). PROPOSED (the hint, and its absence on a limit that holds).
- Needs: counts, measure, reference, solve-report, real-search, default-search, decided-below

```ri
structure def WallD { param t : Length = auto   constraint t >= 3mm   constraint t <= 9mm }
structure def Chk   { sub a : WallD   constraint self.a.t <= 10mm }
structure def ChkU  { param load : Force   sub a : WallD   constraint load / (self.a.t * 20mm) <= 200MPa }
```

| Path | Expect |
|---|---|
| Chk.a.t | 6 mm (decided, by `a`'s own solve; settled by the default, stretch 3 mm to 9 mm) |
| Chk/constraint[0] | satisfied; its report carries no hint |
| ChkU.a.t | 6 mm (decided, by `a`'s own solve) |
| ChkU/constraint[0] | undetermined (cause `load`, which has no value); its report names `a.t`, decided inside `WallD`, and the line `sub a : WallD { t = auto }` |
| (file) | no compile warning |

- Under the options weighed (seat design-claim, section 7): a compile-time warning on every constraint that reads an unknown decided below (`Chk` would warn on every compile, though nothing is wrong); no hint (the verdicts as above, naming the unknowns only).
- Candidates: yes, by halving [GATE θ₁, point 19]. `Chk.a.t`, `ChkU.a.t`: 2mm, 3mm, 6mm, 9mm, 10mm.
- Existing entry: related, `unknowns/definition-autos-only-checked-by-parent`.
- Parse: `73-limit-that-holds-gives-no-hint.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

## Part 9. The default

Models of the default carried elsewhere: the nesting roots (55 mm twice, whatever the beam's own bounds) are `AsmMid` and `AsmTenth` of `nested-child-middle-shapes-parent-answer` (Part 3); `BracketElseFalse` (8.5 mm) is in `conditional-constraint-left-out-where-undetermined` (Part 1); `auto(free)` on a value is `free-auto-on-a-value-is-a-compile-error` (Part 2); the tradeoff form is `cost-robustness-tradeoff-is-not-accepted` and `CostMinBracket` is `cost-objective-on-a-strict-bound-decided-just-inside` (both Part 4, edited in place).

The default (specification 2.2, "Third") chooses a real-valued unknown only where no objective the solve uses reads it directly. For one such unknown, the others held, it is the midpoint of the widest unbroken stretch of values that fit; a stretch's ends need not fit; an `==` is met first and never ends a stretch; a `!=` ends one; a written bound ends one even where it lies outside the range setting. Its decision carries its stretch.

### default-is-the-middle-of-the-widest-stretch-that-fits

- Tests: the default for one real unknown is the midpoint of the widest unbroken stretch of values that fit, whatever the way the constraints are written; a strict and a non-strict bound give the same; a `!=` ends a stretch; two widest stretches of equal width are not unique; an `==` pins its value.
- From: the objectives sheet, question 3a, its table of one-unknown models (`Plain`, `UnitIdiom`, `Spec108`, `Square`, `Stress`, `Slot`); the default's smaller points 1 and 2 (`NotFive`, `NotMiddle`, `StrictPlain`); seat design-default, section 1, sentence 7 (`Pinned`); `examples/cost_robustness_tradeoff.ri`'s `CentralityReference` (was a root of `cost-robustness-tradeoff-sweeps-from-cost-to-middle`, with a plain `auto`).
- Rests on: objectives rulings, 3a, 2026-12-14, "By what fits (Recommended)": "The default is the midpoint of the widest unbroken stretch of values that fit. It depends only on which values fit, never on how a constraint is written or on base units. ... the spec's 10.33 mm becomes 8 mm (a tracked test pins it)". Shown: "`t >= 3mm`, `t <= 12mm`: 7.5 mm; `t / 1mm >= 3`, `t <= 12mm`: 7.5 mm; `t > 1mm`, `t < 25mm`, `t * 2 < 30mm`: 8 mm; `t >= 2mm`, `t * t <= 100mm^2`: 6 mm; a stress limit leaving 6 to 12 mm: 9 mm; a gap from 5 to 9 in 3 to 12: 10.5 mm". The default's smaller points, 2026-12-14, "All four stand": "1. An `==` takes no part in a room ... A strict and a non-strict bound give the same default. A `!=` ends a stretch like any other constraint: `t != 5mm` in 3 to 12 mm gives 8.5 mm. 2. Two widest stretches of equal width are not unique: `t != 7.5mm` in 3 to 12 mm shows 5.25 mm and 9.75 mm."
- Basis: RULED (`Plain`, `UnitIdiom`, `Spec108`, `Square`, `Stress`, `Slot`, `NotFive`, `NotMiddle`, as shown). FOLLOWS (`StrictPlain`, from point 1; `Pinned`, from point 1 and the ruling of 2026-12-12, "As close as possible"; `CentralityReference`: the same values fit as in `Spec108`, shown at 8 mm, and the "10.33 mm becomes 8 mm" of 3a's option names the old engine's λ = 0 answer that a tracked test pins, not this source). Traces (seat catalogue-tracer, Part 3, N9; seat design-default, section 1): `Plain` 3 to 12, 7.5. `UnitIdiom` the same set, 7.5. `Spec108`: `t * 2 < 30mm` is `t` < 15 mm; above 1 to below 15, 8. `Square`: `t * t <= 100mm^2` with `t` ≥ 2 mm is 2 to 10, 6. `Stress`: 12 000 N / (0.01 m · `t`) ≤ 2·10⁸ Pa gives `t` ≥ 0.006 m; 6 to 12, 9. `Slot`: 3 to 5 (width 2) and 9 to 12 (width 3); 10.5. `NotFive`: 3 to 5 (width 2) and 5 to 12 (width 7); 8.5. `NotMiddle`: 3 to 7.5 and 7.5 to 12, width 4.5 each; 5.25 and 9.75. `StrictPlain`: above 3 to below 12, 7.5. `Pinned`: the `==` leaves 20 mm alone. `CentralityReference`: above 1 to below 15, 8.
- Needs: measure, reference, objective, solve-report, real-search, default-search

```ri
structure def Plain       { param t : Length = auto   constraint t >= 3mm   constraint t <= 12mm }
structure def UnitIdiom   { param t : Length = auto   constraint t / 1mm >= 3   constraint t <= 12mm }
structure def Spec108     { param t : Length = auto   constraint t > 1mm   constraint t < 25mm   constraint t * 2 < 30mm }
structure def Square      { param t : Length = auto   constraint t >= 2mm   constraint t * t <= 100mm^2 }
structure def Stress      { param load : Force = 12kN   param w : Length = 10mm   param t : Length = auto
                            constraint t >= 3mm   constraint t <= 12mm   constraint load / (w * t) <= 200MPa }
structure def Slot        { param t : Length = auto   constraint t >= 3mm   constraint t <= 12mm   constraint t <= 5mm or t >= 9mm }
structure def NotFive     { param t : Length = auto   constraint t >= 3mm   constraint t <= 12mm   constraint t != 5mm }
structure def NotMiddle   { param t : Length = auto   constraint t >= 3mm   constraint t <= 12mm   constraint t != 7.5mm }
structure def StrictPlain { param t : Length = auto   constraint t > 3mm   constraint t < 12mm }
structure def Pinned      { param x : Length = auto   constraint x == 20mm   constraint x >= 3mm   constraint x <= 30mm }
structure def CentralityReference { param thickness : Length = auto   constraint thickness > 1mm   constraint thickness * 2 < 30mm }
```

| Path | Expect |
|---|---|
| Plain.t | 7.5 mm (decided; settled by the default, stretch 3 mm to 12 mm); with the searches, within the tolerance the search states |
| UnitIdiom.t | 7.5 mm (decided; settled by the default, stretch 3 mm to 12 mm); the same |
| Spec108.t | 8 mm (decided; settled by the default, stretch 1 mm to 15 mm); the same |
| Square.t | 6 mm (decided; settled by the default, stretch 2 mm to 10 mm); the same |
| Stress.t | 9 mm (decided; settled by the default, stretch 6 mm to 12 mm); the same |
| Slot.t | 10.5 mm (decided; settled by the default, stretch 9 mm to 12 mm); the same |
| NotFive.t | 8.5 mm (decided; settled by the default, stretch 5 mm to 12 mm); within the tolerance the search states, for the reference too: `!=` is the negation of the toleranced `==`, so it fails within 1 µm of 5 mm, the stretch starts at 5.001 mm, and the exact midpoint is 8.5005 mm (seat catalogue-tracer, Part 4, D1) |
| NotMiddle.t | no value: not unique; 5.25 mm and 9.75 mm shown, each within the tolerance the search states (exactly 5.2495 mm and 9.7505 mm, by D1) |
| StrictPlain.t | 7.5 mm (decided; settled by the default, stretch 3 mm to 12 mm); with the searches, within the tolerance the search states |
| Pinned.x | 20 mm (decided; settled: pinned); with the searches, within the tolerance the search states |
| CentralityReference.thickness | 8 mm (decided; settled by the default, stretch 1 mm to 15 mm); with the searches, within the tolerance the search states |

- Under the option not picked (3a, "As written (slack)"): `Spec108` and `CentralityReference` 10.33 mm (31/3); `Slot`, `NotFive`, `NotMiddle` by the largest smallest slack as written. `Pinned` by a stretch with the `==` taken as ending it: 16.5 mm, which point 1 excludes.
- Candidates: yes, by halving [GATE θ₁, point 19], on these lists, each of which meets the rule (a value that does not fit beyond each end of each stretch, and the verdict changing at most once between adjacent listed values): `Plain`, `UnitIdiom`: 2mm, 3mm, 7.5mm, 12mm, 13mm. `Spec108`, `CentralityReference`: 1mm, 8mm, 15mm, 20mm. `Square`: 1mm, 2mm, 6mm, 10mm, 11mm. `Stress`: 5mm, 6mm, 9mm, 12mm, 13mm. `Slot`: 2mm, 3mm, 4mm, 5mm, 7mm, 9mm, 10.5mm, 12mm, 13mm. `NotFive`: 2mm, 3mm, 4mm, 5mm, 6mm, 8.5mm, 12mm, 13mm. `NotMiddle`: 2mm, 3mm, 5.25mm, 7mm, 7.5mm, 8mm, 9.75mm, 12mm, 13mm. `StrictPlain`: 3mm, 7.5mm, 12mm. `Pinned`: yes, 16.5mm, 20mm (20 mm is the only value meeting the `==` exactly).
- Existing entry: none. Close to this catalogue's `solve-left-out/missing-root-parameter-constraint-left-out` (7.5 mm with a constraint left out).
- Parse: `74-default-is-the-middle-of-the-widest-stretch-that-fits.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0. Compile not checked: the one-sided pass (the language specification's 9.3) might not see a two-sided bound through `t * t` or an `or`; if it refuses a root, that is a disagreement to report, not a value.

### default-where-an-objective-leaves-part-of-a-stretch

- Tests: where an objective, through a solve below, leaves only part of a stretch equally good, and reads the unknown only through that solve, the default chooses among what it leaves the value with most room in what fits.
- From: seat design-order, section 4 and its question 4; seat design-default, section 1 and its question 1; specification 2.2, "Third", and Part 5, point 17.
- Rests on: GATE θ₁, specification 2.2, "Third" (PROPOSED): "where the first two comparisons leave only part of a stretch, which needs an objective that the unknown can affect through a solve below without being read by it, the default is the candidate left that has the most room in the stretch" (40 mm on the model; the other reading is the middle of what is left, 25 mm). 2a (`BeamK`'s objective is used for `len`) and 2c (it does not read `len` directly, so the default chooses). Specification 2.2, "Third, the default", and Part 5, point 17.
- Basis: GATE [GATE θ₁, point 17]. Traces (seat design-order, section 4): `a` answers `k` = 0 for `len` up to 40 mm and `len` − 40 mm above. `minimize k` leaves `len` from 10 mm to 40 mm. Rooms in what fits are `len` − 10 and 100 − `len`; among 10 to 40 the smaller is largest at 40 (30 and 60).
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def BeamK { param len : Length   param k : Length = auto
                      constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }
structure def AsmK  { sub a : BeamK { len = auto }   constraint self.a.len >= 10mm   constraint self.a.len <= 100mm }
```

| Path | Expect |
|---|---|
| AsmK.a.len | 40 mm (decided; settled by the default, stretch 10 mm to 100 mm, among the values `minimize k` leaves, 10 mm to 40 mm) [GATE θ₁, point 17]; with the searches, within the tolerance the search states |
| AsmK.a.k | 0 mm (decided, by `a`'s own solve) |
| AsmK, ranks of the part {`a.len`} | rank 0: `minimize k`, writer `AsmK.a`, narrowed |

- Under the other reading of `[GATE θ₁, point 17]` (the middle of what is left, 10 mm to 40 mm): `AsmK.a.len` = (10 + 40) / 2 = 25 mm. With no upper bound on `len` that reading still answers 25 mm, where the PROPOSED reading answers "none found" (seat design-order, section 4).
- Candidates: no: real-valued (the end of what an objective leaves). Illustrative `AsmK/auto[a.len]`: 5mm, 10mm, 25mm, 40mm, 55mm, 100mm, 105mm; the reference ranks the listed values the objective leaves (10, 25 and 40 mm) by their rooms in the stretch found (the plan's decision D15) [GATE θ₁, point 19] and reproduces 40 mm only because it is listed.
- Existing entry: none. No tracked source has this shape (seat design-default, section 1).
- Parse: `75-default-where-an-objective-leaves-part-of-a-stretch.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### default-stretch-reaching-the-range-edge-is-none-found

- Tests: a stretch that ends only at the edge of the range setting gives the unknown no value, "none found", naming the missing bound, whatever other, bounded, stretches exist.
- From: the default's smaller point 4; the escalation esc-11874-3 of 2026-12-14 (`OneSidedProduct`, a one-sided `auto` the compiler cannot prove); seat design-default, section 1, sentence 9 (`SplitOpen`).
- Rests on: the default's smaller points, 2026-12-14, "All four stand": "4. A stretch that ends only at the edge of the range setting (the widest range a search looks in) gives no value, "none found", naming the missing bound." Leo's ruling of 2026-12-14 on esc-11874-3, "At the second gate (Recommended)": "Leaf #11849 gains one test model, a one-sided `auto` the compiler cannot prove (`constraint 2 * t >= 10mm`), so you have a run beside the text." `SplitOpen`: GATE θ₂, the PROPOSED sentence "this holds whatever other, bounded, stretches exist". Specification 2.3, "No bound on that side", and Part 5, point 14.
- Basis: FOLLOWS (`OneSidedProduct`: Leo's choice on esc-11874-3 named the model, not its answer; the answer follows from the default's point 4: the values that fit are `t` ≥ 5 mm, since 2·`t` ≥ 10 mm, and nothing bounds them above, so the stretch runs to the upper edge of the range setting). GATE [GATE θ₂, point 14] (`SplitOpen`). Whether the compile error for a one-sided `auto` that the compiler can prove stays on the new engine is not ruled: gate θ₂ (#11858) brings it (specification 2.3, "No bound on that side", last sentence; the plan's 5.7). `OneSidedProduct` compiles today: the pass abstains on an `auto` outside `auto op e` (seat design-default, section 8).
- Needs: measure, reference, objective, solve-report, settings, real-search, default-search

```ri
structure def OneSidedProduct { param t : Length = auto   constraint 2 * t >= 10mm }
structure def SplitOpen       { param t : Length = auto   constraint t >= 3mm   constraint t <= 5mm or t >= 9mm }
```

| Path | Expect |
|---|---|
| OneSidedProduct.t | value undefined: none found; the decision carries the upper edge of the range setting (10 m for a length) and the missing bound: no constraint bounds `t` above |
| SplitOpen.t | value undefined: none found; the upper edge of the range setting, no constraint bounds `t` above [GATE θ₂, point 14] |

- Under the other reading of `[GATE θ₂, point 14]`: `SplitOpen.t` = 4 mm, the midpoint of the bounded stretch 3 mm to 5 mm, which would let a forgotten bound pass silently (seat design-default, section 1, sentence 9).
- Candidates: yes, by halving [GATE θ₁, point 19]: a run of fitting values that reaches the last listed value answers "none found". `OneSidedProduct.t`: 1mm, 5mm, 100mm. `SplitOpen.t`: 2mm, 3mm, 4mm, 5mm, 7mm, 9mm, 100mm.
- Existing entry: none. Close to this catalogue's `solve-objectives/objective-to-an-unbounded-side-finds-none-naming-the-range` (the same for an objective, ruled 2026-12-13).
- Parse: `76-default-stretch-reaching-the-range-edge-is-none-found.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0. Compile not checked for `SplitOpen`: whether the one-sided pass can prove it bounded on one side only, through an `or`, is the leaf's to check.

### default-stretch-a-limit-ends

- Tests: a stretch ended by a limit met under a trial (path depth), and by no constraint, gives no value, "none found", naming that setting.
- From: seat design-default, section 1, sentence 10, and its question 2 (`Tree` under `TopTree`); specification 2.3, "No bound on that side", and Part 5, point 14.
- Rests on: GATE θ₂, specification 2.3, "No bound on that side" (PROPOSED): "the same where a limit met under a trial, and no constraint, ends a stretch, the reason then naming that setting" (here the path depth). The candidate is still turned down (Q9, 2026-12-10: "a trial that runs into the depth limit is turned down like any other"); the default's point 4 ("none found" at the range edge) and the seven smaller points of 2026-12-12 ("Limits are settings ... running out is a stored reason that names the setting"). Specification 2.3, "No bound on that side", and Part 5, point 14.
- Basis: GATE [GATE θ₂, point 14]. Trace (seat design-default, section 1, question 2): a child exists while `span` > 10 mm, so `s` > 160 mm makes a sixth level; with the path-depth setting set so that five levels exist, `s` fits from 1 mm to 160 mm and is turned down above.
- Run: `[settings]` sets the path-depth setting so that five levels exist (its key is leaf ι's).
- Needs: counts, measure, solve-report, settings, real-search, default-search

```ri
structure def Tree    { param span : Length   constraint span >= 1mm
                        sub child : Tree where span > 10mm { span = self.span / 2 } }
structure def TopTree { let s : Length = auto   constraint s <= 1000mm   sub tree = Tree(span: s) }
```

| Run | Path | Expect |
|---|---|---|
| path depth: five levels | TopTree.s | value undefined: none found; the decision carries the path-depth setting and its value [GATE θ₂, point 14] |

- Under the other reading of `[GATE θ₂, point 14]` (the limit ends the stretch like a constraint): `TopTree.s` = 80.5 mm, (1 + 160) / 2; with six levels, 160.5 mm (seat design-default, section 1, question 2).
- Candidates: no: other reason (the answer turns on what ended the stretch; the entry runs with the searches).
- Existing entry: none. Close to this catalogue's `solve-nesting/recursion-levels-count-for-outer-unknown`.
- Parse: `77-default-stretch-a-limit-ends.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### default-never-ranks-candidates-that-differ-in-an-integer

- Tests: the default never ranks two candidates that differ in an integer unknown: without an objective on the integer both unknowns are not unique; with one, the objective chooses the integer and the default the real unknown, the integer held.
- From: the default's smaller point 3 (`Rack`); seat design-default, section 6 (`RackMin`).
- Rests on: the default's smaller points, 2026-12-14, "All four stand": "3. The default never ranks two candidates that differ in an integer, boolean or enumeration unknown. With `n` an integer from 2 to 4 and `n * pitch <= 120mm`, `pitch >= 10mm`: `n` is not unique, and so is `pitch`." `RackMin`: 2c (`minimize n` reads `n`, not `pitch`) and 3a.
- Basis: RULED (`Rack`). FOLLOWS (`RackMin`). Traces (seat design-default, section 6): with `n` held, `pitch` fits 10 mm to 120 mm / `n`: midpoints 35 mm (`n` = 2), 25 mm (3), 20 mm (4). `Rack`: three best candidates, never ranked by the default. `RackMin`: `minimize n` takes 2; `pitch` 35 mm.
- Needs: counts, measure, reference, objective, solve-report, discrete-search, real-search, default-search, mixed-search

```ri
structure def Rack    { param n : Int = auto   param pitch : Length = auto
                        constraint n >= 2   constraint n <= 4   constraint pitch >= 10mm   constraint n * pitch <= 120mm }
structure def RackMin { param n : Int = auto   param pitch : Length = auto
                        constraint n >= 2   constraint n <= 4   constraint pitch >= 10mm   constraint n * pitch <= 120mm
                        minimize n }
```

| Path | Expect |
|---|---|
| Rack.n | no value: not unique; two of 2, 3, 4 shown |
| Rack.pitch | no value: not unique; two of 35 mm, 25 mm, 20 mm shown (each the default with its `n` held, within the tolerance the search states) |
| RackMin.n | 2 (decided; settled by `minimize n`, rank 0) |
| RackMin.pitch | 35 mm (decided; settled by the default, stretch 10 mm to 60 mm, `n` held at 2); with the searches, within the tolerance the search states |

- Under the options not picked: not stated for this point ("All four stand" was put as one option).
- Candidates: yes, by halving [GATE θ₁, point 19]. `Rack.n`, `RackMin.n`: 1, 2, 3, 4, 5 (exhaustive over a range wider than the bounds). `Rack.pitch`, `RackMin.pitch`: 5mm, 10mm, 30mm, 40mm, 60mm, 65mm; for each `n` held the list holds a value that does not fit beyond each end (5 mm, and 40 mm, 60 mm or 65 mm), and the verdict changes at most once between adjacent listed values.
- Existing entry: none. Close to this catalogue's `solve-objectives/not-unique-is-judged-unknown-by-unknown`.
- Parse: `78-default-never-ranks-candidates-that-differ-in-an-integer.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### default-never-ranks-across-a-real-unknown-an-objective-leaves-tied

- Tests: the default never ranks two candidates that differ in a real unknown an objective reads and leaves tied, so an unknown the default chooses beside it is not unique too.
- From: seat design-default, section 1, sentence 12 (`S2`); seat design-order, section 4 ("Also needed"); specification 2.2, "Third".
- Rests on: PROPOSED. Specification 2.2, "Third": "The default never ranks two candidates that differ in an integer, boolean or enumeration unknown (ruled, the same, point 3). PROPOSED: nor two that differ in a real-valued unknown that an objective reads directly; where such an unknown is not unique, an unknown tied to it is not unique either". 2c's option: "a tied objective is never settled by an unrelated bound".
- Basis: PROPOSED. Trace (seat design-default, section 1): `r` is 2 or 8 (model 9 as ruled). `x` with `r` held at 2 fits 0 to 2, 1; at 8, 0 to 8, 4. Ranking across `r` would pick (8, 4) and settle `r` by `x`'s bound.
- Needs: counts, measure, reference, objective, solve-report, real-search, default-search

```ri
structure def S2 { param r : Real = auto   param x : Real = auto
                   constraint r >= 0   constraint r <= 10   constraint x >= 0   constraint x <= r
                   minimize (r - 2) * (r - 2) * (r - 8) * (r - 8) }
```

| Path | Expect |
|---|---|
| S2.r | no value: not unique; 2 and 8 shown |
| S2.x | no value: not unique; 1 and 4 shown (the default with `r` held at 2 and at 8) |

- Under the reading not proposed (the default ranks across `r`): (8, 4), both decided.
- Candidates: yes, by halving [GATE θ₁, point 19]. `S2.r`: 2, 5, 8 (2 and 8 both give 0, visible in the source). `S2.x`: −1, 0, 1, 4, 9; with `r` held at 2 or at 8 the list holds a value that does not fit beyond each end, and the verdict changes at most once between adjacent listed values.
- Existing entry: none.
- Parse: `79-default-never-ranks-across-a-real-unknown-an-objective-leaves-tied.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### several-tied-unknowns-are-not-built-yet-until-rooms

- Tests: a part with two or more real unknowns that no used objective reads directly, and that the `==` comparison and the objectives do not each pin, answers the failure "not built yet" naming the rooms leaf, until the search for rooms is built; then it answers by rooms.
- From: the objectives sheet, question 3b (`Holes`, `AutoFreeMulti` of `examples/integration_corner_cases.ri` with plain `auto`, here `Corner`, `Rail`, `Sleeve`, `Lever`); seat design-default, section 5 (`Pair`, `PlateW`).
- Rests on: objectives rulings, 3b, 2026-12-14, "Rooms, confirmed when built (Recommended)": "The same rule as for one unknown: largest smallest room, then the next; rooms of different dimensions never compared. Until its search is built such a part answers the failure "not built yet". The four models return to you with run answers at the solve specification's gate." Shown: "`Holes` 10, 20, 30 mm; two unknowns above 0 with a sum below 100 mm: 33.3 mm each; `Rail`: `u` = 800 mm and `v` = 1 mm; `Sleeve`: not unique; `Lever` (an angle tied to a length): not unique." The plan's 5.7, gate θ₂: `Pair` and the `w == 2 * t` plate go to Leo beside them, with run answers. Specification 2.2, "Third, the default", and Part 5, point 20 (`Pair`, `PlateW`).
- Basis: RULED (the failure for `Holes`, `Corner`, `Rail`, `Sleeve` and `Lever`, the five models shown with 3b). FOLLOWS (the failure for `Pair` and `PlateW`: not shown with 3b; its option's "such a part answers the failure "not built yet"" covers them). RULED as shown, confirmed when built (the rooms answers of `Holes`, `Corner`, `Rail`, `Sleeve`, `Lever`) [GATE θ₂, the rooms models]. PROPOSED (the rooms answers of `Pair` and `PlateW`) [GATE θ₂, point 20]. Traces (seat catalogue-tracer, Part 3, N12; seat design-default, section 5): `Holes`: the gaps `a`, `b` − `a`, `c` − `b`, 40 − `c` sum to 40 and are the rooms; all 10 at (10, 20, 30). `Corner`: rooms `x`, `y` and 100 − `x` − `y`, equal at 100/3. `Rail`: `v`'s least room is at most 1, met only at `v` = 1 with `u` ≥ 800; then `u`'s next least room 1000 − `u` is largest at 800. `Sleeve`: every (s, s) with 1 ≤ s ≤ 19 has least room 1. `Lever`: rooms of an angle and a length are never compared; (0.7 rad, 72.5 mm) and (0.2 rad, 60 mm) are each better in one. `Pair`: the `==` leaves the line `u` = `v` + 2 mm; with the `==` not judged, `u`'s rooms are `v` + 2 and 8 − `v`, `v`'s are `v` and 4 − `v`; the least is largest at `v` = 2: (4 mm, 2 mm). `PlateW`: `w`'s rooms are unbounded (only the `==` reads it); `t`'s are `t` − 3 and 9 − `t`: (6 mm, 12 mm).
- Needs: groups, measure, reference, objective, solve-report, real-search, default-search, rooms-search

```ri
structure def Holes  { param a : Length = auto   param b : Length = auto   param c : Length = auto
                       constraint a >= 0mm   constraint a <= b   constraint b <= c   constraint c <= 40mm }
structure def Corner { param x : Length = auto   param y : Length = auto
                       constraint x > 0mm   constraint y > 0mm   constraint x + y < 100mm }
structure def Rail   { param u : Length = auto   param v : Length = auto
                       constraint u >= 0mm   constraint u <= 1000mm   constraint v >= 0mm   constraint v <= 2mm   constraint v <= u / 400 }
structure def Sleeve { param u : Length = auto   param v : Length = auto
                       constraint u >= 0mm   constraint u <= 20mm   constraint v >= 0mm   constraint v <= 20mm
                       constraint u - v <= 1mm   constraint v - u <= 1mm }
structure def Lever  { param swing : Angle = auto   param slot : Length = auto
                       constraint swing >= 0.2rad   constraint swing <= 1.2rad
                       constraint slot >= 20mm   constraint slot <= 100mm
                       constraint 50mm * (swing / 1rad) + 10mm <= slot }
structure def Pair   { param u : Length = auto   param v : Length = auto
                       constraint u == v + 2mm   constraint u >= 0mm   constraint u <= 10mm   constraint v >= 0mm   constraint v <= 4mm }
structure def PlateW { param t : Length = auto   param w : Length = auto
                       constraint w == 2 * t   constraint t >= 3mm   constraint t <= 9mm }
```

| Path | Expect |
|---|---|
| each root's solve (today, and until `rooms-search` is built) | failure "not built yet", naming the kind (several tied real unknowns that no objective reads) and the rooms leaf, leaf μ₂ |
| Holes.a, Holes.b, Holes.c, once `rooms-search` is built | 10 mm, 20 mm, 30 mm (decided; settled by the default) [GATE θ₂, the rooms models]; with the searches, within the tolerance the search states |
| Corner.x, Corner.y, the same | 33.3 mm each (100/3 mm) [GATE θ₂, the rooms models] |
| Rail.u, Rail.v, the same | 800 mm and 1 mm [GATE θ₂, the rooms models] |
| Sleeve.u, Sleeve.v, the same | each no value: not unique; for example (1 mm, 1 mm) and (19 mm, 19 mm) shown [GATE θ₂, the rooms models] |
| Lever.swing, Lever.slot, the same | each no value: not unique [GATE θ₂, the rooms models] |
| Pair.u, Pair.v, the same | 4 mm and 2 mm [GATE θ₂, point 20] |
| PlateW.t, PlateW.w, the same | 6 mm and 12 mm [GATE θ₂, point 20] |

- Under the options not picked (3b, "No default for tied unknowns"): every root not unique. Told with the option: with the cap on `v` tilted by one part in a thousand, `Rail` gives 998.95 mm (taken from the design sitting's seat default-designer, not re-traced). For `PlateW`, the other reading of `[GATE θ₂, point 20]` (the letter of the default's point 4, since `w` alone runs to the range edge both ways): `w` none found (seat design-default, section 5).
- Candidates: no: other reason (a failure today; the rooms answers need μ₂'s reference side, which ranks each listed candidate's rooms found by halving).
- Existing entry: none. `Corner` is `AutoFreeMulti` of `examples/integration_corner_cases.ri` with plain `auto` and `0mm` for its unitless `0`.
- Parse: `80-several-tied-unknowns-are-not-built-yet-until-rooms.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

### free-auto-type-argument-and-placement-forms

- Tests: `auto(free)` written as a type argument or as a placement is not refused: only the value form is a compile error; the type argument resolves as today, to the first candidate by fully qualified name, and the placement compiles.
- From: specification 2.3, "`auto(free)` is not accepted for a value"; `examples/bearing_auto_seal.ri` (`Bearing<auto(free): Seal>()`, cut down to two candidates); the placement form `at auto(free)`, which the grammar accepts (`crates/reify-syntax/tests/harness_syntax_lowering/relate_at_auto_lowering_tests.rs`).
- Rests on: the amendment rulings, 2026-12-15, "Keep both as they are". The option: "Only the value form is refused. The compiler goes on taking the first type by name, with its warning. Adding a type that sorts earlier changes which seal a design gets, with the same warning text. The placement form is left to the pose leaf (task #11860)." The question as put named the forms: "a type argument `Bearing<auto(free): Seal>` (where several types fit, the compiler takes the first by fully qualified name and warns; three tracked sources use it) and a placement `at auto(free)` (one parse-only fixture)". Specification 2.3, "`auto(free)` is not accepted for a value", and the plan's 5.3 (the placement's mark). Today's resolution: `crates/reify-compiler/src/auto_type_param.rs` (under `auto(free)` with two or more feasible candidates, the warning `AutoTypeParamNonUnique`, "selected lexicographically-first").
- Basis: FOLLOWS (the question named the two forms and the option said what is done with each; these two sources and the type chosen were not shown).
- Files: two, each of which compiles.
- Needs: refused-forms (leaf ψ₁ refuses the value form only, and these rows are its check that it refuses nothing more)

```ri
// file free-auto-type-argument-and-placement-forms-type-argument
trait Seal {}
structure def NitrileSeal : Seal { param width : Length = 5mm }
structure def GasketSeal : Seal { param thickness : Length = 2mm }
structure def Bearing<T: Seal> { param bore_diameter : Length = 25mm }
structure def BearingAssembly { sub bearing = Bearing<auto(free): Seal>() }

// file free-auto-type-argument-and-placement-forms-placement
structure def Pin    { param d : Length = 2mm }
structure def Holder { sub pin : Pin at auto(free) }
```

| Path | Expect |
|---|---|
| (file `BearingAssembly`), compile | no error of the second output: `auto(free)` is not refused as a type argument |
| (file `BearingAssembly`), the type argument | `GasketSeal`, the type the compiler chose: the first of the two candidates by fully qualified name (both are in one module, and `GasketSeal` sorts before `NitrileSeal`), as today |
| (file `Holder`), compile | no error of the second output: `auto(free)` is not refused as a placement; what the pose answers is leaf φ's (#11860) and is not pinned here |

- Note: Leo's pick says the compiler goes on taking the first type "with its warning" (`AutoTypeParamNonUnique`, which the old compiler raises today). On the new engine nothing forwards that warning: the second output reports only its own diagnostics and none of the old compile's, which it runs as the resolver, and it has no warnings at all until leaf ψ₃ adds the channel. This entry is leaf ψ₁'s signal, which lands before ψ₃, so no row pins the warning. Whether it is shown after the switch is the session layer's (task #10551).
- Under the options not picked: "Remove both (Recommended)": each file a compile error of the second output, `auto(free)` not accepted as a type argument (where a plain `auto: Seal` is the "ambiguous" error naming `GasketSeal` and `NitrileSeal`) and as a placement. "Decide later, by name": not stated.
- Candidates: no: other reason (nothing is solved: a type argument is resolved by the compiler, and the pose is leaf φ's).
- Existing entry: none.
- Parse: `81-free-auto-type-argument-and-placement-forms-type-argument.ri` exit 0; `81-free-auto-type-argument-and-placement-forms-placement.ri` exit 0 (sources unchanged). No `ERROR` or `MISSING` node in any tree that exited 0.

### two-roots-of-an-equality-are-not-unique

- Tests: an unknown that the `==` comparison leaves with two or more separate values is not unique, and the default does not choose between them, whatever room each value has.
- From: the objectives rulings, question 4, the models shown before his second answer ("`side * side == 1`, plain: not unique"); the objectives sheet, question 4, its table (the rows `side * side == 1` and `n` beside `x == n * 1mm`, column "Removed"); seat catalogue-tracer, Part 3, N14; specification 2.2, "Third" (which names this entry). `UnitBounded` is the amendment's, to show that bounds which give one root more room change nothing.
- Rests on: objectives rulings, question 4, 2026-12-14 and 2026-12-15, "Change to: remove it": "`auto(free)` is no longer accepted for a value; every `auto` is plain, and a tie is reported with two candidates until the writer adds a constraint or an objective." Shown before the second answer: "`n` from 1 to 4, plain: not unique; `side * side == 1`, plain: not unique". Specification 2.2, "Third": "An unknown that the `==` comparison leaves with two or more separate values is not unique, and the default does not choose between them". `Steps`: the default's point 3, 2026-12-14, "All four stand": "The default never ranks two candidates that differ in an integer, boolean or enumeration unknown."
- Basis: RULED (`Unit`, as shown). FOLLOWS (`UnitBounded`; `Steps`). Traces: `Unit`: `side`·`side` = 1 holds at `side` = 1 (1 × 1 = 1) and `side` = −1 (−1 × −1 = 1) and at no other real value; no other constraint and no objective; the `==` comparison leaves these two, which are separate values: not unique, −1 and 1 shown. `UnitBounded`: both roots lie in −5 to 10 (−5 ≤ −1 and 1 ≤ 10), so both fit and the `==` leaves both: not unique, as `Unit`. `Steps`: with `n` from 1 to 4, the candidates (1, 1 mm), (2, 2 mm), (3, 3 mm), (4, 4 mm) each meet `x == n * 1mm` exactly (`x` = `n` × 1 mm); they differ in the integer `n`, which the default never ranks; `x` differs among them too, and the `==` leaves it four separate values: `n` and `x` each not unique.
- Needs: counts, measure, reference, objective, solve-report, discrete-search, real-search, default-search, mixed-search

```ri
structure def Unit        { param side : Real = auto   constraint side * side == 1 }
structure def UnitBounded { param side : Real = auto   constraint side * side == 1   constraint side >= -5   constraint side <= 10 }
structure def Steps       { param n : Int = auto   param x : Length = auto
                            constraint n >= 1   constraint n <= 4   constraint x == n * 1mm }
```

| Path | Expect |
|---|---|
| Unit.side | no value: not unique; −1 and 1 shown (with the searches, each within the tolerance the search states) |
| UnitBounded.side | no value: not unique; −1 and 1 shown (with the searches, each within the tolerance the search states) |
| Steps.n | no value: not unique; two of 1, 2, 3, 4 shown |
| Steps.x | no value: not unique; two of 1 mm, 2 mm, 3 mm, 4 mm shown, each with its `n` (with the searches, each within the tolerance the search states) |

- Under the specification's text before its correction of 2026-12-15, which met the `==` first and then let the default choose among what it left, by most room in the stretch (the stretch with the `==` not judged is −5 to 10): `UnitBounded.side` = 1, the root with more room. At −1 the room is the smaller of −1 − (−5) = 4 and 10 − (−1) = 11, so 4; at 1 it is the smaller of 1 − (−5) = 6 and 10 − 1 = 9, so 6; 6 > 4. That reading is superseded: the specification now says the default does not choose between values the `==` leaves.
- Under the options not picked (question 4; the objectives sheet's table, which gives them for the form written `auto(free)`): "Stands: solver's choice": `side` 1 or −1 with a note; `n` one of 1 to 4 with `x` following it. "Change to: fixed by the design": `side` −1 with a warning; `n` = 1 and `x` = 1 mm. The table gives the plain form's answer, not unique, under "Removed".
- Candidates: yes. `Unit.side`, `UnitBounded.side`: −2, −1, 0, 1, 2 (−1 and 1 meet the `==` exactly and the others miss it; that `side`·`side` = 1 has exactly these two real roots is visible in the source, so the reference's two best candidates are the definition's). `Steps.n`: 0, 1, 2, 3, 4, 5 (exhaustive over a range wider than the bounds); `Steps.x`: 1mm, 2mm, 3mm, 4mm (for each `n` the one value meeting the `==` exactly).
- Existing entry: none. The tracked source `examples/best_practices/discrete_choice.ri` writes this model with `auto(free)` (the objectives sheet, question 4, "2 with two roots"); leaf ψ₆ lists its change (a bound, `side > 0`).
- Parse: `82-two-roots-of-an-equality-are-not-unique.ri` exit 0. No `ERROR` or `MISSING` node in any tree that exited 0.

---

## Models of the documents not carried

- Sitting Q12 and Q11 measurements (the beam with 10 × 10 and 100 × 100 listed candidates; formula chains of 1, 10 and 100): performance figures, not answers. The beam is carried as `nested-only-fitting-point` and `nested-child-middle-shapes-parent-answer`.
- Sitting Q13 rows without a model of their own: pose unknowns; connector parameters; type arguments written `auto` (the form `auto(free)` as a type argument and as a placement, which stays, ruled 2026-12-15, is carried by `free-auto-type-argument-and-placement-forms`). The mixed fixture is carried as `discrete-and-real-unknowns-in-one-part`.
- The second tracked mixed fixture, `tests/prd-gate/fixtures/discrete_mixed_money.ri` (`DCM4Money`: the same problem with `minimize unit_cost * t`). Leaf α carried it as the corpus file `solve-searches/discrete-and-real-unknowns-in-one-part-money`, pinning the old engine's answer, which composes the margin for `Money` objectives with a mixed part (`crates/reify-eval/tests/harness_engine/discrete_mixed_e2e.rs::discrete_mixed_money_twin_composes_the_robustness_floor` asserts `up` true, `t` within 1e-6 of 3.06, and one `RobustnessFloorApplied`). Under the objectives rulings (question 5, "Remove both (Recommended, held loosely)": "one fixture's 3.06 becomes 3.0") a cost objective is an objective like any other: `t >= (if up then 3.0 else 5.0)` is not strict, so `minimize unit_cost * t` takes (true, 3.0), decided, with no note (seat catalogue-tracer, section "Counts", the corpus file). Basis RULED. Leaf α₂ changes that file: `t` 3.0, the note of a floor removed, and the word `cost-forms` dropped from its needs (it keeps `mixed-search`). The tracked test changes at the switch (the plan's decision D14).
- Sitting Part 1 "Settled by building": the pinned entries `braces-guard-reads-writer-unknown` and `index-past-end-on-trial-rejects-candidate` are already corpus entries (the second carries the count model above).
- Task #6572's first case (an `auto` constrained only inside a `where` block, which the old engine's solver never sees): carried by the existing corpus entry `unknowns/guarded-auto-and-constraint-bear-when-present` (its root `GK`: `m` unguarded, `constraint self.m == 10mm` under `where g > 0.0`; pinned 10 mm, with candidates, `needs` `solve-forced`, so leaf ε₃ runs it with the reference). Its answer is the specification's (the constraint is present, counts and is a link). No entry is added. The task's second case (a nested else-arm) can run only after #10648 (the plan's 11).
- The ruling of 2026-12-13 on a strict bound says "The same with a `let` naming the bound, and for `maximize` under `<`. An integer under `>` has a best and is not affected." Those three forms were stated and not shown on a model; `objective-on-a-strict-bound-decided-just-inside` carries only the two models shown.
- Rulings Q9, "a trial that runs into the depth limit is turned down like any other", and specification 2.1's PROPOSED "the same for another limit or a kernel error that the candidate causes": stated rules with no source; the limit's value is a setting.
- Specification Part 5 points 6, 8, 9 and 11: stated without a model. Point 3 has its nearest models in `constraint-violated-at-every-value-still-counts` and `instance-made-through-function-value-taken-whole`; point 12 in `nested-only-fitting-point` (the searches' "none found" beside the reference's 48 mm) and `money-objective-on-a-feasible-region-is-decided-just-inside` (was `floored-cost-objective-on-a-feasible-region-is-not-no-value`).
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
| `unknowns/definition-objective-on-use-site-auto-open` | Asm.d/made[0].t | decided: above 5 mm and at most 5.001 mm, within the tolerance the search states; the decision carries a note that the bound is strict | FOLLOWS, from three rulings: 2026-12-09, "Yes: 5 mm (Recommended)" (`Plate`'s `minimize t` follows the unknown moved to the use site), the objectives rulings' 2a, 2026-12-13, "Like a constraint (Recommended)" (it is used for every unknown of the owner that can affect it, whatever the owner writes) and 2026-12-13, "Just inside the bound (Recommended)" (under the strict `t > 5mm`, with nothing above, the objective presses on a strict bound). No list can reproduce it: the row runs with the searches only |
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

Each carries the word `solve-real`, which leaf α retires. In its place each needs the words below (rule: the header's), beside the instance plan's words it already lists. A real value that a search must find is exact for the reference and, with the searches, within the tolerance the search states. The amendment re-traced every answer below that rests on the default under the objectives rulings' 3a; none changes (seat catalogue-tracer, section "Counts", "Last part B"), and each now rests on a ruling where it rested on the PROPOSED middle.

| Entry | Needs, in place of `solve-real` | Pinned answers the rulings or the specification put in doubt |
|---|---|---|
| `braces/braces-constraint-bears-on-instance-auto` | counts, measure, objective, real-search, default-search | `Rig.motor.shaft_d` 17.5 mm is the default over a stretch with one strict end, above 15 mm to 20 mm: (15 + 20) / 2 = 17.5. Since the amendment it rests on rulings: 3a, 2026-12-14 ("the midpoint of the widest unbroken stretch of values that fit"), and default point 1 ("A strict and a non-strict bound give the same default"). Unchanged (seat catalogue-tracer, section "Counts", Last part B) |
| `made-instances/inline-or-wrapped-constructor-same-answer` | counts, measure, objective, real-search | none: `minimize u` at a closed bound, 3 mm. That a wrapped call answers as the inline one is the plan's 5.3 (PROPOSED), which names this entry |
| `trial-infeasibility/index-past-end-under-trial-infeasible` | gap-origins, objective, discrete-search | none: `minimize n` over an integer count, 3. A candidate whose trial reads past the end is turned down (2026-12-09, "Turned down (Recommended)"), which is the relation of leaf γ₂ |
| `unknowns/auto-in-constructor-argument-is-holders-unknown` | counts, measure, reference, objective, real-search, default-search | `Asm.d/made[0].t` 5.5 mm is the default, the midpoint of 3 mm to 8 mm (3a, 2026-12-14); unchanged |
| `unknowns/auto-owned-by-writer-sub-and-value-alike` | counts, measure, objective, real-search, default-search | `TopS.asm.a.len` and `TopV.asm/made[0].a.len` 55 mm are the default, the midpoint of 10 mm to 100 mm (3a); unchanged |
| `unknowns/child-default-objective-shapes-parent-answer` | measure, reference, objective, real-search, default-search | `Asm.a.k` 30 mm is the child's default (`k` = `len`/2, 3a); `Asm.a.len` 60 mm then follows by `==` closeness (ruled 2026-12-12); unchanged |
| `unknowns/definition-autos-only-checked-by-parent` | counts, measure, objective, real-search, default-search | `Asm.a.len` and `Asm.b.len` 55 mm are each part's default (3a); unchanged; the two violated verdicts hold for any rule that gives two identical problems one answer. Since question 1 (2026-12-13) a violated constraint that reads an unknown decided below carries the hint naming it and its claim line (the plan's decision D20; leaf ψ₅, word `decided-below`), which leaf α₂ may pin here |
| `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown` | counts, measure, reference, real-search | none; Last part A gives its open rows |
| `unknowns/use-site-auto-borne-through-passed-value` | counts, measure, reference, objective, real-search, default-search | `Asm.c/made[0].t` 5 mm is the default, the midpoint of 4 mm to 6 mm (3a); unchanged |
| `values/closed-value-auto-decided-inside-made-instance` | counts, measure, objective, real-search | none: `minimize t` at a closed bound, 3 mm; the holder's `c.t > 5mm` only checks (nesting, ruled 2026-12-12) |
| `values/value-carries-type-parameters-and-decided-values` | measure, objective, real-search | none from the rulings. It also needs what no word of this plan builds: a structure value carrying the values decided at or below it, which the instance layer answers `Unbuilt::OpeningDecidedValues` (`crates/reify-eval-instances/src/adapter/open.rs`; task #11465, pending), so it keeps waiting after this plan's words are built unless α tags it with that task's word |

## Last part C. Existing entries the default touches

Leaf α₂ widens the lists and re-pins the answers listed below; a leaf that finds another such entry widens its list, records it in the entry's `note`, and disputes its answer if the answer then differs (the plan's section 6), and does not edit the answer; entries whose unknown is discrete or pinned by an `==` (and those whose unknown an objective decides, that no value fits, or that are never tried) are untouched. The reason: the plan's reference solver (leaf ζ) finds the default for a real unknown itself. It tries each listed value, halves between a listed value that fits and an adjacent one that does not to find where a run of fitting values ends, and answers the midpoint; a run of fitting values that reaches the first or the last listed value answers "none found" (the plan's 5.6, step 1; specification Part 5, point 19) [GATE θ₁, point 19]. The existing corpus entries were written for a test solver that takes the first listed candidate that holds, so some list too few values, or pin a listed value that is not the midpoint. This part is a sweep made by hand, and may have missed an entry.

The sweep read every `.toml` under `crates/reify-eval-instances/tests/corpus/` that names candidates (`git grep -l -i 'candidates' -- 'crates/reify-eval-instances/tests/corpus/*/*.toml'` at main `e698fda7d7`), and its `.ri`: 99 files, of which 83 list candidates for 147 unknowns (the other 16 mention candidates only in prose). Each unknown is in one class:

- The default chooses it: 29 unknowns in 24 files, the table below. 25 of them, in 20 files, need a wider list; 4 lists already meet the rule. Two pinned answers change, both already rows of the amendment's table: `BracketElseFalse.t` 7.5 mm to 8.5 mm (#10) and `Asm.y` not unique to 5 mm (#25). No other pinned answer changes.
- An `==` pins it, or the `==` comparison leaves its part one candidate: 57 unknowns in 37 files.
- An objective the solve uses reads it and decides it, or leaves it not unique: 19 unknowns in 15 files.
- No value fits (its constraints contradict, or an inner solve has no value whatever it is given): 17 unknowns in 10 files.
- Nothing is tried (a cycle, or a failure before the first trial): 14 unknowns in 8 files.
- Discrete (an integer or a boolean): 11 unknowns in 8 files.

Every answer in the table is the default's, which the reference gives only through leaf ζ's finder (word `objective`, by the header's rule: "the reference's side of the default") and the searches through leaf μ (`default-search`). Most of these files list neither word today (they carry the instance plan's `solve-forced`, which leaf ε₃ runs with the reference); leaf α₂ adds `objective` to the needs of each file in this table whose unknown the default chooses, so that the file waits for leaf ζ and never meets the reference before the default exists. It adds no search word: a file that lists candidates runs with the reference. The catalogue's own entry `instance-made-in-braces-belongs-to-writer` lists both. A file may hold unknowns of several classes. "In order of value" below is how the finder reads a list, whatever order it is written in. A stretch of zero width (`>= 4mm` beside `<= 4mm`) is one value, and the default's answer is that value; its list needs a value that does not fit on each side.

| Entry | Unknown | The values that fit (traced) | The list today | The list as widened | Pinned today | The answer by the default (traced) | Basis of the new answer | Change |
|---|---|---|---|---|---|---|---|---|
| `braces/braces-constraint-forces-instance-auto` | `Rig.motor.shaft_d` | `Motor`'s 4 mm to 20 mm with the braces' `>= 20mm`: 20 mm alone | 12mm, 25mm, 20mm | as today: in order of value 12, 20, 25, and only 20 fits | 20 mm | 20 mm, the one value of a stretch of zero width | FOLLOWS | none |
| `braces/braces-constraint-reads-sibling-solved-value` | `Asm.b.shaft_d` | 4 mm to 20 mm with the braces' `<= 4mm`: 4 mm alone | 20mm, 4mm (4 mm, the one fitting value, is the lowest listed: "none found") | 3mm, 4mm, 20mm | 4 mm | 4 mm (zero width) | FOLLOWS | list only |
| `braces/braces-constraint-reads-writer-scope` | `Rig.m.d` | `d >= floor` (0 mm), `d <= 15mm`, the braces' `d >= self.bore` (15 mm): 15 mm alone | 10mm, 15mm (15 mm, the one fitting value, is the highest listed) | 10mm, 15mm, 16mm | 15 mm | 15 mm (zero width) | FOLLOWS | list only |
| `braces/braces-guard-reads-writer-unknown` | `Asm.n` | with the `==` not judged, 3 mm to 5 mm; `self.a.t == 6mm` holds only where the guard `n > 4mm` gives `a.t` 6 mm (else 3 mm, 3 mm off), so the `==` leaves above 4 mm to 5 mm, a run and not one value | 3mm, 5mm (both fit: the run reaches both ends) | 2mm, 3mm, 5mm, 6mm | `n` not pinned; `Asm.a/braces/guard[0]` true, `Asm.a.t` 6 mm | `n`: among what the `==` leaves, the most room in 3 mm to 5 mm is the smaller of `n` − 3 and 5 − `n`, which is 5 − `n` above 4 mm and grows toward 4 mm, so just above 4 mm [GATE θ₁, point 17] (the open end as at a strict bound, specification Part 5, point 18); under the other reading of point 17, (4 + 5) / 2 = 4.5 mm. Every such `n` is above 4 mm: the guard holds and `a.t` is 6 mm | the pinned rows FOLLOWS; `n` PROPOSED | list only; the pinned rows hold |
| `determinacy-tests/constrained-agrees-at-made-and-opened` | `Asm.c/made[0].t` | `t >= 3mm`, `t <= 3mm`: 3 mm alone | 4 mm, 3 mm (3 mm is the lowest listed) | 2mm, 3mm, 4mm | 3 mm | 3 mm (zero width) | FOLLOWS | list only |
| `evaluator-reads/or-operand-constructor-call-makes-instance` | `Asm/auto[f3#0.t]` | `Plate`'s `t >= 3mm`, `t <= 3mm`: 3 mm alone | 1 mm, 3 mm (3 mm is the highest listed) | 1mm, 3mm, 4mm | `Asm.f3/made[0].t` 3 mm | 3 mm (zero width) | FOLLOWS | list only |
| `guards-and-presence/guard-reads-another-instances-solved-value` | `Asm.a.t` | `Plate`'s 4 mm alone | 3 mm, 4 mm (4 mm is the highest listed) | 3mm, 4mm, 5mm | 4 mm | 4 mm (zero width) | FOLLOWS | list only |
| `guards-and-presence/guard-reads-own-solved-unknown` | `Panel.t` | 5 mm to 7 mm (the guard decides only `rib`'s presence, and `Rib` writes no constraint) | 4 mm, 6 mm (6 mm fits and is the highest listed) | 4mm, 6mm, 8mm | `t` not pinned; `Panel.rib` present, `Panel.rib.h` 2 mm | 6 mm, (5 + 7) / 2; 6 > 4, so `rib` is present and the pinned rows hold | FOLLOWS | list only; the pinned rows hold |
| `purposes/purpose-braces-and-use-site-auto-on-one-sub` | `Holder/auto[b.t]` | `Bracket`'s `t >= 2mm` with the braces' `t <= 2mm` (the purpose does not count): 2 mm alone | 3mm, 1mm, 2mm | as today: in order of value 1, 2, 3, and only 2 fits | 2 mm | 2 mm (zero width) | FOLLOWS | none |
| `purposes/purpose-inside-owner-still-only-checks` | `Bracket.t` | 1 mm to 2 mm (the purpose does not count) | 3mm, 1mm (1 mm fits and is the lowest listed) | 0.5mm, 1mm, 3mm | `t` not pinned (the rows are verdicts; the file's note says the test solver takes 1 mm) | 1.5 mm, (1 + 2) / 2; the pinned verdicts hold: 1.5 ≥ 1 and 1.5 ≤ 2 satisfied, the purpose's 1.5 ≥ 3 violated | FOLLOWS | list; the note's 1 mm becomes 1.5 mm |
| `solve-braces/instance-made-in-braces-belongs-to-writer` | `Rig1.m.shaft_d`, `Rig2.m.shaft_d`, `Rig3.m.shaft_d` | `shaft_d >= 4mm`, `shaft_d <= 4mm`: 4 mm alone (the flange's `d >= 5mm` belongs to the writer and does not count) | 5mm, 4mm (4 mm is the lowest listed) | 3mm, 4mm, 5mm | 4 mm each | 4 mm each (zero width) | RULED AS SHOWN (2026-12-09, "The writer's: 4 mm") | list only (the catalogue's entry #15 carries the widened list) |
| `solve-left-out/conditional-constraint-left-out-where-undetermined` | `BracketElseFalse.t` | above 5 mm to 12 mm | 4mm, 5mm, 7.5mm, 12mm (12 mm fits and is the highest listed) | 4mm, 5mm, 8.5mm, 12mm, 13mm | 7.5 mm | 8.5 mm, (5 + 12) / 2 | RULED AS SHOWN (3a: "a 7.5 mm of 9 December becomes 8.5 mm") | answer changes (amendment #10) |
| the same | `BracketElseTrue.t` | 3 mm to 12 mm, as specification 2.1 is written | 4mm, 5mm, 7.5mm, 12mm (both ends listed values that fit) | 2mm, 3mm, 7.5mm, 12mm, 13mm | 7.5 mm | 7.5 mm, (3 + 12) / 2 [GATE θ₁, point 17 for the other readings, 5 mm or 4 mm] | PROPOSED | list only |
| `solve-left-out/missing-root-parameter-constraint-left-out` | `Bracket.t` | 3 mm to 12 mm (the stress constraint is left out at every `t`) | 3mm, 7.5mm, 12mm (both ends fit) | 2mm, 3mm, 7.5mm, 12mm, 13mm | 7.5 mm | 7.5 mm, (3 + 12) / 2 | RULED AS SHOWN (3a: "`t >= 3mm`, `t <= 12mm`, 7.5 mm") | list only (amendment #9) |
| `solve-nesting/nested-child-middle-shapes-parent-answer` | `AsmH.a.k` (the child's own, under each outer `len`) | 0 mm to `len` | 10mm, 30mm, 60mm (10 mm, the lowest, fits under every `len` listed) | −10mm, 0mm, 30mm, 60mm, 130mm (under `len` = 20, 60 or 120 mm, −10 mm and 130 mm do not fit, and the verdict changes at most once between adjacent values) | 30 mm | 30 mm, (0 + 60) / 2 at `len` = 60 mm, where the parent's `==` holds | RULED AS SHOWN (2026-12-12, "Nesting is the meaning": 60 mm and 30 mm) | list only (amendment #39) |
| `solve-objectives/child-objective-on-own-unknown-does-not-steer-parent` | `Asm/auto[a.len]` | 10 mm to 100 mm | 10mm, 55mm, 100mm (both ends fit) | 5mm, 10mm, 55mm, 100mm, 105mm | 55 mm | 55 mm, (10 + 100) / 2 | RULED AS SHOWN (2a and 2c: "the model of 9 December: `len` = 55 mm") | list only (amendment #23) |
| `solve-objectives/container-objective-does-not-reach-child-unknown` | `P.c.k` | 2 mm to 8 mm | 2mm, 5mm, 8mm (both ends fit) | 1mm, 2mm, 5mm, 8mm, 9mm | 5 mm (with the note the amendment removes, #27) | 5 mm, (2 + 8) / 2 | RULED AS SHOWN (question 1, model 3: "`k` = 5 mm (its own default)") | list only (amendment #27) |
| `solve-objectives/objective-leaves-a-part-untouched` | `S.w` | 1 mm to 5 mm | 1mm, 3mm, 5mm (both ends fit) | 0mm, 1mm, 3mm, 5mm, 6mm | 3 mm | 3 mm, (1 + 5) / 2 | FOLLOWS | list only (amendment #32) |
| `solve-objectives/use-site-objective-leaves-other-unknown-tied` | `Asm.y` | with `a.len` held at 10 mm, 0 mm to 10 mm | 0mm, 5mm, 10mm (both ends fit) | −1mm, 0mm, 5mm, 10mm, 21mm | not unique | 5 mm, (0 + 10) / 2 | RULED AS SHOWN (2c, model 5: "`len` = 10 mm and `y` = 5 mm") | answer changes (amendment #25) |
| `unknowns/argument-made-instance-does-not-bear-on-receivers-auto` | `RigA.m.shaft_d`, `RigB.m.shaft_d` | 4 mm alone, as in `solve-braces/instance-made-in-braces-belongs-to-writer` | 5mm, 4mm (4 mm is the lowest listed) | 3mm, 4mm, 5mm | 4 mm each | 4 mm each (zero width) | RULED AS SHOWN (2026-12-09, "The writer's: 4 mm", forms 1 and 2) | list only |
| `unknowns/auto-in-constructor-argument-is-holders-unknown` | `Asm/auto[d#0.t]` | `Plate`'s `t >= 3mm` with `Asm`'s `d.t <= 8mm`: 3 mm to 8 mm | 2mm, 9mm, 5.5mm | as today: in order of value 2, 5.5, 9, and only 5.5 fits | 5.5 mm | 5.5 mm, (3 + 8) / 2 | FOLLOWS | none |
| `unknowns/child-default-objective-shapes-parent-answer` | `Asm.a.k` (the child's own) | 0 mm to `len` | 30mm (alone: under `len` = 60 mm it fits and is both ends of the list) | −10mm, 0mm, 30mm, 60mm, 130mm, as for `AsmH` above | 30 mm | 30 mm at `len` = 60 mm, as `AsmH` | RULED AS SHOWN (2026-12-12, "Nesting is the meaning") | list only |
| `unknowns/parent-constraint-only-checks-forced-child-auto` | `TopS.asm/auto[a.len]` | `Beam`'s `len >= 55mm`, `len <= 55mm`: 55 mm alone (`TopS`'s `== 70mm` is outside the owner `asm` and only checks) | 70mm, 55mm (55 mm is the lowest listed) | 54mm, 55mm, 70mm | 55 mm | 55 mm (zero width) | FOLLOWS | list only |
| `unknowns/two-autos-in-one-expression-two-unknowns` | `Asm/auto[both#0.t]` | `Lo`'s 1 mm alone (the two unknowns share no link, so each is a part of its own) | 5mm, 1mm (1 mm is the lowest listed) | 0.5mm, 1mm, 5mm | not pinned; `Asm.both` 6 mm | 1 mm (zero width) | FOLLOWS | list only |
| the same | `Asm/auto[both#1.t]` | `Hi`'s 5 mm alone | 1mm, 5mm (5 mm is the highest listed) | 1mm, 5mm, 6mm | not pinned; `Asm.both` 6 mm | 5 mm (zero width); `both` = 1 + 5 = 6 mm, as pinned | FOLLOWS | list only |
| `unknowns/use-site-auto-borne-through-passed-value` | `Asm/auto[c#0.t]` | `Plate`'s `>= 3mm`, `Widget`'s `>= 4mm`, `Fidget`'s `<= 6mm`: 4 mm to 6 mm | 3mm, 7mm, 5mm | as today: in order of value 3, 5, 7, and only 5 fits | 5 mm | 5 mm, (4 + 6) / 2 | FOLLOWS | none |

The amendment's own answer change in a file with no list, `solve-nesting/nested-child-middle-shapes-parent-answer`'s `AsmH10` (220/3 mm and 110/3 mm become 60 mm and 30 mm), is row #39 of the amendment's table, which gives its list.

Untouched, by class, each file with the unknowns of that class:

- An `==` pins it, or the `==` comparison leaves its part one candidate (57): `braces/braces-constraint-reads-parent-unknown` (`Rig.w`, `Rig.m.shaft_d`); `braces/braces-constraint-reads-sibling-solved-value` (`Asm.a.shaft_d`); `braces/guarded-assignment-given-or-unknown-per-instance` (`Asm.a.w`, `Asm.b.t`, `Asm.b.w`: `b.t` fits only at 3 mm and the `==` then pins `b.w`); `collections/forall-constraints-bear-on-owner-auto` (`Asm.t`); `collections/keyed-entries-have-own-unknowns` (`Manifold.vents["a"].gap`, `Manifold.vents["b"].area`); `collections/one-unknown-per-keyed-entry` (`Manifold/auto[vents["a"].w]`, `Manifold/auto[vents["b"].w]`); `instances-and-arguments/argument-cycle-only-when-solve-reads-it` (`Asm.b.t`); `made-instances/made-instance-follows-outer-trial-argument` (`Asm.w`, `Asm.c/made[0].depth`); `paths/keyed-entry-autos-have-distinct-paths` (`M/auto[vents["a"].w]`, `M/auto[vents["b"].w]`); `paths/unnamed-steps-name-their-nodes` (`Asm/auto[a.len]`); `purposes/instance-made-in-purpose-constraint-does-not-bear` (`Bracket.t`); `purposes/purpose-only-checks-subjects-own-auto` (`Holder.b.t`); `solve-answers/gap-cause-followed-through-let` (`BracketLet.t`, `BracketInline.t`); `solve-braces/what-a-sub-is-given-is-read-before-its-first-trial` (`Rig.w`, `Rig.m.shaft_d`); `solve-counts/instance-made-behind-named-function` (`AsmN.u`); `solve-counts/owner-constraint-on-child-decision-counts` (`Asm.a.k`); `solve-counts/owner-constraint-reads-child-member-the-unknown-cannot-affect` (`AsmS.u`, `AsmV.u`); `solve-counts/owner-fault-independent-of-unknown-does-not-count` (`Asm.x`); `solve-left-out/missing-root-parameter-constraint-left-out` (`BracketForced.t`); `solve-nesting/absent-link-splits-unknowns-into-parts` (`S.b`); `solve-nesting/nested-child-middle-shapes-parent-answer` (`AsmH/auto[a.len]`); `solve-nesting/nested-only-fitting-point` (`Asm/auto[a.len]`, `Asm.a.k`); `solve-objectives/equality-met-as-closely-as-possible` (`Eq.x`, `EqBound.x`); `solve-objectives/not-unique-is-judged-unknown-by-unknown` (`Lid.wall`, `LidUntied.wall`); `unknowns/absent-sub-unknown-left-out-of-solve` (`Asm.x`); `unknowns/auto-inside-sub-argument-call-owned-by-writer` (`Asm/auto[d.p#0.t]`); `unknowns/child-auto-decided-per-instance` (`Asm.a.len`, `Asm.b.len`); `unknowns/child-default-objective-shapes-parent-answer` (`Asm/auto[a.len]`); `unknowns/guarded-auto-and-constraint-bear-when-present` (`Top.on.m`, `Top.k.m`); `unknowns/owner-constraint-bears-through-child-solve` (`Asm/auto[a.len]`, `Asm.a.k`); `unknowns/owner-unknown-found-where-child-feasible` (`Asm/auto[a.len]`, `Asm.a.k`); `unknowns/pass-through-auto-lets-top-constraint-bear` (`TopS/auto[asm.a_len]`); `unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown` (`AsmS.u`, `AsmV.u`); `unknowns/trial-independent-violation-does-not-bear` (`Asm.x`); `unknowns/undetermined-presence-in-solve-left-open` (`Asm.x`); `unknowns/use-site-autos-solved-with-child-bounds` (`Asm/auto[a.len]`, `Asm/auto[b.len]`); `values/auto-argument-either-form-and-as-value` (`Holder/auto[b.bore]`, `Holder/auto[c.bore]`).
- An objective the solve uses reads it and decides it, or leaves it not unique (19): `solve-counts/guard-the-unknown-controls-removes-a-broken-part` (`Asm.x`); `solve-counts/owner-constraint-on-child-decision-counts` (`Asm.u`); `solve-left-out/missing-root-parameter-constraint-left-out` (`BracketMin.t`); `solve-objectives/child-objective-on-own-unknown-does-not-steer-parent` (`Asm.a.k`); `solve-objectives/container-objective-cannot-choose-child-own-unknown` (`PanelAtUse/auto[r.n]`, `TopPass/auto[m.leaf_t]`); `solve-objectives/container-objective-does-not-reach-child-unknown` (`P.w`); `solve-objectives/objective-leaves-a-part-untouched` (`S.t`); `solve-objectives/objective-term-links-only-what-it-reads` (`Frame.post`, `FrameLet.post`, `FrameTwo.post`); `solve-objectives/plain-auto-with-equal-best-values-not-unique` (`S.x`); `solve-objectives/use-site-objective-leaves-other-unknown-tied` (`Asm/auto[a.len]`); `solve-objectives/use-site-objective-through-a-let` (`AsmA/auto[p.t]`, `AsmB.u`); `solve-objectives/written-objective-on-a-bounded-unknown` (`Rib.th`); `solve-searches/discrete-and-real-unknowns-in-one-part` (`DCM4.t`); `solve-searches/real-answer-near-zero` (`Balance.r`); `unknowns/solve-across-recursive-instance-left-open` (`Top.s`).
- No value fits (17): `braces/braces-conflict-unsatisfiable-or-violated` (`Rig.m1.shaft_d`); `solve-answers/inner-part-broken-whatever-given-takes-outer-value` (`Outer.x`, `Outer.i.k`); `solve-answers/solve-that-finds-nothing-answers-a-value` (`S.x`); `solve-counts/constraint-violated-at-every-value-still-counts` (`Asm.x`); `solve-counts/instance-made-through-function-value-taken-whole` (`AsmF.u`); `solve-left-out/left-out-constraint-still-ties` (`Tie.a`, `Tie.b`); `solve-nesting/absent-link-splits-unknowns-into-parts` (`S.a`); `solve-objectives/objective-term-links-only-what-it-reads` (`Frame.rail`, `FrameLet.rail`, `FrameTwo.rail`, `FrameProd.rail`, `FrameProd.post`); `unknowns/child-bounds-make-use-site-solve-unsatisfiable` (`Asm/auto[a.len]`, `Asm/auto[b.len]`); `values/failed-solve-inside-value-leaves-value-existing` (`Top.c/made[0].t`).
- Nothing is tried (14): `braces/braces-constraint-reads-sibling-solved-value` (`Pair.a.shaft_d`, `Pair.b.shaft_d`); `braces/braces-constraint-reads-writer-scope` (`RigA.m.d`, `RigB.m.d`); `instances-and-arguments/argument-cycle-holds-through-let-chain` (`Asm.a.t`); `solve-braces/what-a-sub-is-given-is-read-before-its-first-trial` (`RigA.m.d`, `RigB.m.d`); `solve-braces/writer-flange-read-by-braces-constraint-is-cycle` (`Rig.m.shaft_d`); `solve-left-out/counting-constraint-that-fails-blocks-the-solve` (`S.x`); `solve-nesting/loop-between-solves-is-cycle` (`Asm.a.k`, `Asm.b.k`); `unknowns/sibling-or-self-result-arguments-cycle` (`Loop.a.k`, `Asm.a.k`, `Asm.b.k`).
- Discrete (11): `collections/solved-count-creates-elements-after-solve` (`Manifold.n`); `solve-answers/candidate-that-makes-the-gap-is-turned-down` (`M.n`, `S.n`); `solve-answers/gap-cause-followed-through-let` (`LetForm.n`, `InlineForm.n`); `solve-objectives/free-auto-takes-one-and-says-so` (`Pins.n`); `solve-objectives/not-unique-is-judged-unknown-by-unknown` (`Lid.clips`, `LidUntied.clips`); `solve-objectives/plain-auto-with-equal-best-values-not-unique` (`N.n`); `solve-searches/discrete-and-real-unknowns-in-one-part` (`DCM4.up`); `trial-infeasibility/index-past-end-on-trial-rejects-candidate` (`M.n`).
