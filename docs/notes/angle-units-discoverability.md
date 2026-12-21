# Angle-units discoverability: acceptance walk

## Provenance

| Field | Value |
|---|---|
| PRD | `docs/prds/v0_6/angle-units-surface-convergence.md`, leaf ρ (row B12), the integration gate of Phase 4 (docs-truth), after ο (exemplar) and π (cheatsheet index line) |
| Task | #6916 |
| Branch | `task/6916`. BEFORE at `d8e52e4753` (`Merge task/7082 into main`, the merge-base). The four `$S` files there are byte-identical to the plan-time base `00257efef8` (`git diff --quiet` exits 0). FIRST PASS at `00c5287518`, the commit "docs(reify-design skill): index angles_and_torque.ri; a bare angle is rejected, not bad style" (plan step-5). SECOND PASS at `3b4bd9a4be`, the commit "docs(units, angles chunks): route the rotate-by-an-angle and torque-rating goals to angles_and_torque.ri". FINAL at `79db8e8969`, the commit "docs(reify-design skill): state why 5N*m is an Energy on the angles_and_torque.ri bullet". Branch shas are pre-rebase; the subject identifies the commit after a rebase. BEFORE's sha is on `main` and stays reachable. The three pass shas are pre-rebase objects that no branch reaches, so `git gc` will drop them. To re-run a pass's block, find its commit by subject (`git log -F --grep='<subject>'`, since the subjects hold regex characters such as `*`) and use that sha. A rebased commit's tree carries whatever `main` held at the rebase, so its output can show different line numbers from the blocks below. |
| Date | The first pass was judged before the SECOND PASS commit was written (author time 2026-12-16 19:43 UTC). Every block below was re-run at its sha on 2026-12-16 19:51 UTC. |
| Acceptance kind | `manual`: this committed transcript is the acceptance |
| Instrument | `git grep -n -i -E '<pattern>' <rev> -- $S` |
| `$S` | `crates/reify-mcp/src/tools/chunks/units.md crates/reify-mcp/src/tools/chunks/angles.md examples/best_practices/INDEX.md .claude/skills/reify-design/SKILL.md` |

`angles.md` is in `$S` because the units chunk's § *Angles and Torque* routes
there by topic name (`angles` of `reify_language_reference`). An author who
fetches `units` and follows that pointer reads it next.

**Why grep is the instrument.** Reify has no intent-search engine. An author
reaches a rule through a topic chunk fetch (`reify_language_reference`), or by
grepping `examples/best_practices/INDEX.md`, which that file's "How to use this
index" section tells them to do before probing. So the walk greps those
surfaces for the words a goal phrase reduces to. Using `git grep <rev>` makes
every run reproducible at its sha. Grep is line-based, so a goal phrase counts
only where it sits whole on one source line. Every repair below keeps it so.

**The patterns were fixed in the plan, before any exemplar, INDEX or SKILL
wording existed:**

| Goal | Query | Pattern |
|---|---|---|
| G1 "rotate this 45 degrees" | Q1a | `rotat(e\|ing)` |
| G1 | Q1b | `degrees?\b\|45 ?deg` |
| G2 "give this a torque rating" | Q2a | `torque` |
| G2 | Q2b | `rating\|rated` |

**Verdict rule, applied per surface.** A query hits a surface only if one of
its hit lines meets all three conditions:

- (a) the line is prose or an INDEX/SKILL row, not a line inside a code fence,
  a ```` ```reify-rejected-angle ```` block, a quoted diagnostic or a
  `<!-- SYNC` comment;
- (b) it sits in a section or row that states what the goal needs. For G1:
  a bare angle is rejected, so write `45deg` (`deg` or `rad`). For G2: `Nm` or
  `N*m/rad`, and that `N*m` is an Energy, with the reason (no angle divisor;
  work = torque × angle);
- (c) that section or row names `angles_and_torque.ri`.

An author may reduce a goal to either of its words, so a goal HITS a surface
only when both of its queries hit there. Each goal is judged on every surface.
The sibling walk, `docs/notes/dimensioned-construction-discoverability.md`,
explains why judging at query level is not enough: an intent-first INDEX row
hits from the first pass while the units chunk, the surface a `units` topic
fetch returns, still dead-ends.

## Verdict table

A MISS names, for each query that failed, the first condition its closest
line failed. One letter means both queries failed there; `no hit` means the
query matched no line on that surface. The table gives its evidence as
heading or row anchors, not line numbers. The prose under each stdout block
below does cite `file:line`. Each such cite is a line at the sha of the block
above it (BEFORE, FIRST PASS or FINAL), unless the cite names its pass, as in
"BEFORE's units.md:436". It is not a line at any later tip: later edits to
these files shift their lines.

| Goal | Surface | BEFORE | FIRST PASS | SECOND PASS | FINAL | Evidence at FINAL (anchor) |
|---|---|---|---|---|---|---|
| G1 | units.md | MISS (Q1a b, Q1b c) | MISS (Q1a b, Q1b c) | HIT | **HIT** | § *Angles and Torque*: "Rotating a part by an angle, say 45 degrees", and the exemplar line |
| G1 | angles.md | MISS (c) | MISS (c) | HIT | **HIT** | § *Writing an Angle*: the opening rule, and the pointer "Rotating a part by an angle, worked and compile-gated" |
| G1 | INDEX.md | MISS (no hit) | HIT | HIT | **HIT** | the `angles_and_torque.ri` row |
| G1 | SKILL.md | MISS (no hit) | HIT | HIT | **HIT** | the *Angles and torque — rotating by an angle, and rating a torque* bullet |
| G2 | units.md | MISS (b) | MISS (b) | HIT | **HIT** | § *Angles and Torque*: "Rating a torque, such as a motor's torque rating", the reason, and the exemplar line |
| G2 | angles.md | MISS (Q2a c, Q2b a) | MISS (Q2a c, Q2b a) | HIT | **HIT** | § *Torque, Energy and the Angle Dimension*: "How to write a torque, such as a motor's torque rating", and the pointer "Rating a torque, worked and compile-gated" |
| G2 | INDEX.md | MISS (no hit) | HIT | HIT | **HIT** | the `angles_and_torque.ri` row |
| G2 | SKILL.md | MISS (Q2a no hit, Q2b b) | MISS (b) | MISS (b) | **HIT** | the same bullet, after it gained the reason |

What each pass changed:

- FIRST PASS: the chunks are byte-identical to BEFORE
  (`git diff --quiet d8e52e4753 00c5287518 -- <units.md> <angles.md>` exits
  0). So the chunk verdicts and chunk lines are BEFORE's, and the FIRST PASS
  blocks below show only the INDEX and SKILL lines.
- SECOND PASS: changed only the two chunks. Its INDEX and SKILL lines are
  FIRST PASS's, and its chunk lines are FINAL's (FINAL changed only
  SKILL.md). So it has no block of its own.

## Per-query evidence

Each block is real stdout. Matched lines longer than 160 characters are cut and
marked `…`.

### G1 "rotate this 45 degrees", Q1a `rotat(e|ing)`

```
$ git grep -n -i -E 'rotat(e|ing)' d8e52e4753 -- $S   # BEFORE
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:16:- the angle of `rotate`, `rotate_around`, `revolve`, `draft` and `circular_pattern`;
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:35:    let turned  = rotate(g, dir(0, 0, 1), 45deg)
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:36:    let pivoted = rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5rad)
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:67:rotate(g, dir(0, 0, 1), 45)                                               -->  rotate(g, dir(0, 0, 1), …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:68:rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5)                -->  rotate_around(g, point3 …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:81:rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad`
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:105:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_bare_ang …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:106:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_around_b …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:327:`mirror` and the `point3` pivot of `rotate_around`: their bare arguments are caught at build/eval
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:396:  and at check for rotate's and rotate_around's axis and mirror's normal (direction-typing ι-a) —
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:397:    rotate's and mirror's PINNED by
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:398:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_vector_ax …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:400:    rotate_around's axis is the same Direction slot kind, not separately pinned
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:417:`angle`'s operands, `rotate`'s and `rotate_around`'s axis, `mirror`'s, `half_space`'s and `arc`'s
```

Before this task, Q1a misses both chunks:

- units.md misses on (b). Every hit is about `rotate`'s or `rotate_around`'s
  axis or pivot (§ *Dimensioned Geometry Arguments*), and :396-400 are inside
  a `<!-- SYNC` comment as well.
- angles.md misses on (c). Its :16 list item is the angle rule's position
  list, which meets (a) and (b), but no section names an exemplar.
  :35-36 and :67-68 are fenced or rejected-angle rows, :81 is a quoted
  diagnostic, and :105-106 are SYNC cites.

```
$ git grep -n -i -E 'rotat(e|ing)' 00c5287518 -- $S | grep -v -F /chunks/   # FIRST PASS (INDEX/SKILL lines)
00c5287518:.claude/skills/reify-design/SKILL.md:54:- **Quantities:** number + unit, no space — `80mm`, `90deg`, `2.5kg`, `1.5e-3m`. A bare number at a dimension …
00c5287518:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
00c5287518:.claude/skills/reify-design/SKILL.md:109:  `deg` or `rad` (`rotate(g, dir(0, 0, 1), 45deg)`, `circular_pattern(h, ax, n, 360deg)`), and a
00c5287518:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

The INDEX row and the SKILL bullet (:108-109) hit. The SKILL "Quantities"
bullet (:54) states the rule but names no exemplar.

```
$ git grep -n -i -E 'rotat(e|ing)' 79db8e8969 -- $S   # FINAL
79db8e8969:.claude/skills/reify-design/SKILL.md:54:- **Quantities:** number + unit, no space — `80mm`, `90deg`, `2.5kg`, `1.5e-3m`. A bare number at a dimension …
79db8e8969:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
79db8e8969:.claude/skills/reify-design/SKILL.md:109:  `deg` or `rad` (`rotate(g, dir(0, 0, 1), 45deg)`, `circular_pattern(h, ax, n, 360deg)`), and a
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:16:- the angle of `rotate`, `rotate_around`, `revolve`, `draft` and `circular_pattern`;
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:35:    let turned  = rotate(g, dir(0, 0, 1), 45deg)
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:36:    let pivoted = rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5rad)
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:67:rotate(g, dir(0, 0, 1), 45)                                               -->  rotate(g, dir(0, 0, 1), …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:68:rotate_around(g, point3(0mm, 0mm, 0mm), dir(0, 0, 1), 1.5)                -->  rotate_around(g, point3 …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:81:rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad`
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:95:Rotating a part by an angle, worked and compile-gated:
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:108:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_bare_ang …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:109:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_around_b …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:327:`mirror` and the `point3` pivot of `rotate_around`: their bare arguments are caught at build/eval
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:396:  and at check for rotate's and rotate_around's axis and mirror's normal (direction-typing ι-a) —
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:397:    rotate's and mirror's PINNED by
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:398:    crates/reify-compiler/tests/harness_type_checking/builtin_arg_signature_tests.rs::rotate_vector_ax …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:400:    rotate_around's axis is the same Direction slot kind, not separately pinned
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:417:`angle`'s operands, `rotate`'s and `rotate_around`'s axis, `mirror`'s, `half_space`'s and `arc`'s
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:435:Rotating a part by an angle, say 45 degrees: write `45deg` (or a radian value such as `1.5rad`).
79db8e8969:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

Compared with BEFORE, FINAL gains exactly these lines:

- units.md:435, which opens § *Angles and Torque*; the section's last line (:443)
  names the exemplar;
- angles.md:95, the exemplar pointer in § *Writing an Angle*;
- the INDEX row;
- the three SKILL lines.

### G1 "rotate this 45 degrees", Q1b `degrees?\b|45 ?deg`

```
$ git grep -n -i -E 'degrees?\b|45 ?deg' d8e52e4753 -- $S   # BEFORE
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:10:An angle argument takes an `Angle`, so write its unit: `45deg` or `1.5rad`. At an angle position a
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:11:bare number is **rejected** with a diagnostic. It is not read as degrees, and it is not read as
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:26:**`circular_pattern` no longer reads a bare number as degrees.** It used to take a bare `360` as
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:27:360 degrees and warn about it. That warning is gone: a bare `360` is now an error like a bare angle
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:35:    let turned  = rotate(g, dir(0, 0, 1), 45deg)
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:67:rotate(g, dir(0, 0, 1), 45)                                               -->  rotate(g, dir(0, 0, 1), …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:72:circular_pattern(g, axis_z(point3(20mm, 0mm, 0mm)), 6, 360)               -->  circular_pattern(g, axi …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:81:rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad`
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:114:  circular_pattern's bare 360 is an error, no longer degrees — PINNED by
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:390:  a unit in a NURBS degree, point count, weight or knot is not reported (#9256) — UNPINNED, prose only …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:407:weights, knot values, polynomial degrees, `scale` factors and indices are dimensionless by
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:412:weights, knots, degrees and point counts are not checked yet (#9256); write them bare because it
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:435:At a geometry-operation or topology-selector angle position, write `45deg` or `1.5rad`; a bare
```

Before this task:

- units.md misses on (c). Its `degree` hits (:390, :407, :412) are NURBS
  polynomial degree, and :390 is inside a SYNC comment. The `45deg` arm does
  reach :435, the angle-rule sentence in § *Angles and Torque*, which meets (a)
  and (b). But that section named no exemplar, so it fails (c).
- angles.md:10-11 and :26-27 state the rule in prose and fail only on (c).
- INDEX.md and SKILL.md have no hit at all.

```
$ git grep -n -i -E 'degrees?\b|45 ?deg' 00c5287518 -- $S | grep -v -F /chunks/   # FIRST PASS (INDEX/SKILL lines)
00c5287518:.claude/skills/reify-design/SKILL.md:54:- **Quantities:** number + unit, no space — `80mm`, `90deg`, `2.5kg`, `1.5e-3m`. A bare number at a dimension …
00c5287518:.claude/skills/reify-design/SKILL.md:109:  `deg` or `rad` (`rotate(g, dir(0, 0, 1), 45deg)`, `circular_pattern(h, ax, n, 360deg)`), and a
00c5287518:.claude/skills/reify-design/SKILL.md:110:  bare number there is rejected, not read as degrees. A torque is `5Nm` or `5N*m/rad`; `5N*m` is
00c5287518:.claude/skills/reify-design/SKILL.md:179:- **Always units** on physical quantities. `param width : Length = 80mm`, never `param width = 80`. An angle …
00c5287518:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

The INDEX row and the SKILL bullet (:109-110) hit. SKILL.md:54 and :179 are
the "Quantities" and "Always units" bullets. Both now state the rejection, but
neither names an exemplar, so they do not count.

```
$ git grep -n -i -E 'degrees?\b|45 ?deg' 79db8e8969 -- $S   # FINAL
79db8e8969:.claude/skills/reify-design/SKILL.md:54:- **Quantities:** number + unit, no space — `80mm`, `90deg`, `2.5kg`, `1.5e-3m`. A bare number at a dimension …
79db8e8969:.claude/skills/reify-design/SKILL.md:109:  `deg` or `rad` (`rotate(g, dir(0, 0, 1), 45deg)`, `circular_pattern(h, ax, n, 360deg)`), and a
79db8e8969:.claude/skills/reify-design/SKILL.md:110:  bare number there is rejected, not read as degrees. A torque is `5Nm` or `5N*m/rad`; `5N*m` is
79db8e8969:.claude/skills/reify-design/SKILL.md:179:- **Always units** on physical quantities. `param width : Length = 80mm`, never `param width = 80`. An angle …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:10:An angle argument takes an `Angle`, so write its unit: `45deg` or `1.5rad`. At an angle position a
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:11:bare number is **rejected** with a diagnostic. It is not read as degrees, and it is not read as
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:26:**`circular_pattern` no longer reads a bare number as degrees.** It used to take a bare `360` as
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:27:360 degrees and warn about it. That warning is gone: a bare `360` is now an error like a bare angle
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:35:    let turned  = rotate(g, dir(0, 0, 1), 45deg)
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:67:rotate(g, dir(0, 0, 1), 45)                                               -->  rotate(g, dir(0, 0, 1), …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:72:circular_pattern(g, axis_z(point3(20mm, 0mm, 0mm)), 6, 360)               -->  circular_pattern(g, axi …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:81:rotate: angle argument expects Angle, got Int; pass a dimensioned angle such as `45deg` or `1.5rad`
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:117:  circular_pattern's bare 360 is an error, no longer degrees — PINNED by
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:390:  a unit in a NURBS degree, point count, weight or knot is not reported (#9256) — UNPINNED, prose only …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:407:weights, knot values, polynomial degrees, `scale` factors and indices are dimensionless by
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:412:weights, knots, degrees and point counts are not checked yet (#9256); write them bare because it
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:435:Rotating a part by an angle, say 45 degrees: write `45deg` (or a radian value such as `1.5rad`).
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:437:degrees and not read as radians.
79db8e8969:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

Compared with BEFORE, FINAL gains these lines:

- units.md:435 and :437, which open § *Angles and Torque*. BEFORE's :435 rule
  sentence is rewritten as :435-437;
- the INDEX row;
- SKILL.md:54, :109, :110 and :179.

### G2 "give this a torque rating", Q2a `torque`

```
$ git grep -n -i -E 'torque' d8e52e4753 -- $S   # BEFORE
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:1:# Angles and Torque
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:3:How to write an angle, and how to spell a torque. The rest of the unit system — dimensions,
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:120:## Torque, Energy and the Angle Dimension
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:121:<!-- TORQUE-SECTION -->
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:123:Angle is the 8th base dimension, not dimensionless. That is what keeps a torque apart from an
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:124:energy: both are a force times a length, and a torque is that per radian of turn. Trig functions
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:127:**How to write a torque:** `5Nm` or `5N*m/rad`, which are the same value. `Nm` is case-distinct
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:130:**Why `5N*m` is not a torque.** Work is `tau * theta`, and `theta` carries `rad`, so `tau` must
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:132:the same value as `5J`. Adding a torque to an energy is a type error, and so is declaring one as the
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:139:    param rated  : Torque = 5N*m        // an Energy: no angle divisor
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:140:    param stored : Energy = 5N*m/rad    // a Torque: the reverse mistake
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:145:parameter 'rated' declared `Scalar[Torque]` but its initializer evaluates to `Scalar[Energy]`; declar …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:146:parameter 'stored' declared `Scalar[Energy]` but its initializer evaluates to `Scalar[Torque]`; decla …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:153:names the import to add. The dimension names `Torque` and `Energy` are built in and need no import.
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:159:    param rated : Torque = 5Nm
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:160:    param peak  : Torque = 12N*m/rad
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:162:    // A torque times the angle it turns through is an energy.
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:172:    angles_chunk_smoke.rs::torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:174:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:175:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:176:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:177:  `Nm` is a Torque equal to `N*m/rad`, case-distinct from `nm` — PINNED by
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:178:    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_torque_is_case_distinct_from_n …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:179:    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_equals_n_times_m_per_rad_and_i …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:42:and no `type` declaration, `Torque` included. Two pairs are two names for one dimension:
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:46:`Length`, `Mass`, `Time`, `Current`, `Temperature`, `AmountOfSubstance`, `LuminousIntensity`, `Angle`, …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:52:picker, reads back as the same dimension and scale. `reify eval` prints a torque as
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:53:`5 m^2·kg·s^-2·rad^-1`. Glued to its number with no space, `5m^2·kg·s^-2·rad^-1` is the same torque,
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:84:    param pasted  : Torque = 5N·m/rad
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:85:    param printed : Torque = 5m^2·kg·s^-2·rad^-1
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:110:  `5 · 3` being a syntax error, and the `reify eval` rendering of a torque — UNPINNED here;
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:432:## Angles and Torque
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:436:number there is rejected. A torque is `5Nm` or `5N*m/rad`; `5N*m` is an Energy. Every angle
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:498:**Torque is `N·m/rad`** by the same crossing: work is `tau * theta` and `theta` carries `rad`, so `tau …
```

Before this task:

- units.md misses on (b). The only rule prose is :436, which gives the
  spelling and says `5N*m` is an Energy but not why. The reason is at :498,
  in a different section (§ *Turning a Ratio into an Angle (and Back)*), which
  names `angle_crossings.ri`, not this exemplar. The other hits are the
  dimension list (:42, :46), the `reify eval` rendering (:52-53, :110) and
  fenced code (:84-85).
- angles.md misses on (c). § *Torque, Energy and the Angle Dimension*
  (:123-132) states the spelling and the reason in prose, but names no
  exemplar.

```
$ git grep -n -i -E 'torque' 00c5287518 -- $S | grep -v -F /chunks/   # FIRST PASS (INDEX/SKILL lines)
00c5287518:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
00c5287518:.claude/skills/reify-design/SKILL.md:110:  bare number there is rejected, not read as degrees. A torque is `5Nm` or `5N*m/rad`; `5N*m` is
00c5287518:.claude/skills/reify-design/SKILL.md:111:  an Energy. → `angles_and_torque.ri`
00c5287518:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

The INDEX row hits: it states `5Nm` / `5N*m/rad`, that `5N*m` is an Energy,
and why. The SKILL bullet (:108-111) **misses on (b)**. It states the
spelling and that `5N*m` is an Energy, but not the reason.

That near-miss was not caught when the first pass was judged: the SECOND
PASS commit's message records SKILL.md as hitting both goals. It was caught
while this transcript was written, by re-judging the bullet against (b) as
fixed in the plan, and is repaired at FINAL.

```
$ git grep -n -i -E 'torque' 79db8e8969 -- $S   # FINAL
79db8e8969:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
79db8e8969:.claude/skills/reify-design/SKILL.md:110:  bare number there is rejected, not read as degrees. A torque is `5Nm` or `5N*m/rad`; `5N*m` is
79db8e8969:.claude/skills/reify-design/SKILL.md:111:  an Energy, not a torque: no angle divisor, and work = torque × angle. → `angles_and_torque.ri`
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:1:# Angles and Torque
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:3:How to write an angle, and how to spell a torque. The rest of the unit system — dimensions,
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:96:`examples/best_practices/angles_and_torque.ri`.
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:123:## Torque, Energy and the Angle Dimension
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:124:<!-- TORQUE-SECTION -->
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:126:Angle is the 8th base dimension, not dimensionless. That is what keeps a torque apart from an
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:127:energy: both are a force times a length, and a torque is that per radian of turn. Trig functions
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:130:**How to write a torque**, such as a motor's torque rating: `5Nm` or `5N*m/rad`, which are the same
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:133:**Why `5N*m` is not a torque.** Work is `tau * theta`, and `theta` carries `rad`, so `tau` must
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:135:the same value as `5J`. Adding a torque to an energy is a type error, and so is declaring one as the
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:142:    param rated  : Torque = 5N*m        // an Energy: no angle divisor
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:143:    param stored : Energy = 5N*m/rad    // a Torque: the reverse mistake
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:148:parameter 'rated' declared `Scalar[Torque]` but its initializer evaluates to `Scalar[Energy]`; declar …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:149:parameter 'stored' declared `Scalar[Energy]` but its initializer evaluates to `Scalar[Torque]`; decla …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:156:names the import to add. The dimension names `Torque` and `Energy` are built in and need no import.
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:162:    param rated : Torque = 5Nm
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:163:    param peak  : Torque = 12N*m/rad
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:165:    // A torque times the angle it turns through is an energy.
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:171:Rating a torque, worked and compile-gated: `examples/best_practices/angles_and_torque.ri`.
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:177:    angles_chunk_smoke.rs::torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:179:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:180:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:181:    crates/reify-compiler/tests/harness_diagnostics_robustness/param_default_type_mismatch_tests.rs:: …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:182:  `Nm` is a Torque equal to `N*m/rad`, case-distinct from `nm` — PINNED by
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:183:    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_torque_is_case_distinct_from_n …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:184:    crates/reify-compiler/tests/harness_units/torque_unit_tests.rs::nm_equals_n_times_m_per_rad_and_i …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:42:and no `type` declaration, `Torque` included. Two pairs are two names for one dimension:
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:46:`Length`, `Mass`, `Time`, `Current`, `Temperature`, `AmountOfSubstance`, `LuminousIntensity`, `Angle`, …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:52:picker, reads back as the same dimension and scale. `reify eval` prints a torque as
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:53:`5 m^2·kg·s^-2·rad^-1`. Glued to its number with no space, `5m^2·kg·s^-2·rad^-1` is the same torque,
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:84:    param pasted  : Torque = 5N·m/rad
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:85:    param printed : Torque = 5m^2·kg·s^-2·rad^-1
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:110:  `5 · 3` being a syntax error, and the `reify eval` rendering of a torque — UNPINNED here;
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:432:## Angles and Torque
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:438:Rating a torque, such as a motor's torque rating: write `5Nm` or `5N*m/rad`, the same value.
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:439:`5N*m` is an Energy, not a torque: it has no angle divisor, and work = torque × angle. Every angle
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:443:Worked, compile-gated exemplar: `examples/best_practices/angles_and_torque.ri`.
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:503:**Torque is `N·m/rad`** by the same crossing: work is `tau * theta` and `theta` carries `rad`, so `tau …
79db8e8969:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

Compared with BEFORE, FINAL gains these lines:

- units.md:438-439 and :443;
- angles.md:96 and :171, the two exemplar pointers;
- the INDEX row;
- the three SKILL lines, where :111 now carries the reason.

angles.md:96 matches only through the exemplar's file name; it is the
second line of the § *Writing an Angle* pointer. Two of the lines are
rewrites, not additions: BEFORE's units.md:436 became :435-439, and BEFORE's
angles.md:127 became :130.

### G2 "give this a torque rating", Q2b `rating|rated`

```
$ git grep -n -i -E 'rating|rated' d8e52e4753 -- $S   # BEFORE
d8e52e4753:.claude/skills/reify-design/SKILL.md:8:Help the user author parametric designs in `.ri` files. Be terse and focus on getting the design right and ite …
d8e52e4753:.claude/skills/reify-design/SKILL.md:146:- **Dev (HMR + debug MCP):** `scripts/run-gui-dev.sh [file.ri]` — vite on `:${REIFY_VITE_PORT:-1420}`, debug …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:63:     separated by the arrow, never wrapped. `//` annotations are stripped before scraping. The
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:138:structure def MotorRating {
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:139:    param rated  : Torque = 5N*m        // an Energy: no angle divisor
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:145:parameter 'rated' declared `Scalar[Torque]` but its initializer evaluates to `Scalar[Energy]`; declar …
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:159:    param rated : Torque = 5Nm
d8e52e4753:crates/reify-mcp/src/tools/chunks/angles.md:163:    let work : Energy = rated * 90deg
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:59:The curated labels, meaning the GUI's unit ladders and the `@display` vocabulary, are plain ASCII:
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:106:    crates/reify-compiler/src/annotations/display.rs::display_label_vocabulary_is_ascii_after_the_cura …
d8e52e4753:crates/reify-mcp/src/tools/chunks/units.md:297:     FORMAT IS LOAD-BEARING: one row per line, the two columns separated by the arrow
```

Before this task, every Q2b hit fails (a) or (b):

- Several are substring hits on other words: SKILL.md:8 and :146
  ("iterating"), units.md:59 and :106 ("curated"), and units.md:297 and
  angles.md:63 ("separated", inside format comments).
- angles.md's real `rated` hits (:138-139, :145, :159, :163) are all fenced
  code or a quoted diagnostic.

```
$ git grep -n -i -E 'rating|rated' 00c5287518 -- $S | grep -v -F /chunks/   # FIRST PASS (INDEX/SKILL lines)
00c5287518:.claude/skills/reify-design/SKILL.md:8:Help the user author parametric designs in `.ri` files. Be terse and focus on getting the design right and ite …
00c5287518:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
00c5287518:.claude/skills/reify-design/SKILL.md:150:- **Dev (HMR + debug MCP):** `scripts/run-gui-dev.sh [file.ri]` — vite on `:${REIFY_VITE_PORT:-1420}`, debug …
00c5287518:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

The INDEX row ("a motor's torque rating") and SKILL.md:108 ("rating a torque")
hit the pattern. The SKILL bullet fails (b), as under Q2a.

```
$ git grep -n -i -E 'rating|rated' 79db8e8969 -- $S   # FINAL
79db8e8969:.claude/skills/reify-design/SKILL.md:8:Help the user author parametric designs in `.ri` files. Be terse and focus on getting the design right and ite …
79db8e8969:.claude/skills/reify-design/SKILL.md:108:- **Angles and torque — rotating by an angle, and rating a torque**: an angle argument carries
79db8e8969:.claude/skills/reify-design/SKILL.md:150:- **Dev (HMR + debug MCP):** `scripts/run-gui-dev.sh [file.ri]` — vite on `:${REIFY_VITE_PORT:-1420}`, debug …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:63:     separated by the arrow, never wrapped. `//` annotations are stripped before scraping. The
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:130:**How to write a torque**, such as a motor's torque rating: `5Nm` or `5N*m/rad`, which are the same
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:141:structure def MotorRating {
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:142:    param rated  : Torque = 5N*m        // an Energy: no angle divisor
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:148:parameter 'rated' declared `Scalar[Torque]` but its initializer evaluates to `Scalar[Energy]`; declar …
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:162:    param rated : Torque = 5Nm
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:166:    let work : Energy = rated * 90deg
79db8e8969:crates/reify-mcp/src/tools/chunks/angles.md:171:Rating a torque, worked and compile-gated: `examples/best_practices/angles_and_torque.ri`.
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:59:The curated labels, meaning the GUI's unit ladders and the `@display` vocabulary, are plain ASCII:
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:106:    crates/reify-compiler/src/annotations/display.rs::display_label_vocabulary_is_ascii_after_the_cura …
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:297:     FORMAT IS LOAD-BEARING: one row per line, the two columns separated by the arrow
79db8e8969:crates/reify-mcp/src/tools/chunks/units.md:438:Rating a torque, such as a motor's torque rating: write `5Nm` or `5N*m/rad`, the same value.
79db8e8969:examples/best_practices/INDEX.md:61:| `angles_and_torque.ri` | **Rotate a part by an angle** (e.g. 45 degrees): an angle argument carries `deg` or `r …
```

FINAL gains these prose hits:

- units.md:438;
- angles.md:130 and :171;
- the INDEX row and SKILL.md:108, unchanged since the FIRST PASS.

Each one sits in a section or row that states the spelling and the reason and
names the exemplar.

## Wording changed because the walk failed it

1. **units.md, § *Angles and Torque*** (SECOND PASS commit). The section still
   opens `<!-- ANGLES-XREF -->` and still routes to topic `angles`. It now
   carries:
   - "Rotating a part by an angle, say 45 degrees: write `45deg`", with the
     rejection on the next line;
   - "Rating a torque, such as a motor's torque rating: write `5Nm` or
     `5N*m/rad`";
   - the reason: "`5N*m` is an Energy, not a torque: it has no angle divisor,
     and work = torque × angle";
   - the line "Worked, compile-gated exemplar:
     `examples/best_practices/angles_and_torque.ri`."

   This fixed G1 and G2 on the units chunk. The chunk is 29857 bytes, under the
   36 KiB retrieval ceiling. The `.ri` cite floor in
   `crates/reify-compiler/tests/harness_doc_chunks/units_chunk_smoke.rs`
   (`MINIMUM_RI_FILES`) rose from 3 to 4, the exact live count.
2. **angles.md** (SECOND PASS commit). § *Writing an Angle* gains the pointer
   "Rotating a part by an angle, worked and compile-gated:
   `examples/best_practices/angles_and_torque.ri`."
   § *Torque, Energy and the Angle Dimension* changes in two places:
   - its spelling line now reads "How to write a torque, such as a motor's
     torque rating";
   - it gains the pointer "Rating a torque, worked and compile-gated: …".

   This fixed G1 and G2 there on (c), and Q2b on (a). The `.ri` cite floor in
   `crates/reify-compiler/tests/harness_doc_chunks/angles_chunk_smoke.rs`
   rose from 0 to 1, as a named `MINIMUM_RI_FILES`.
3. **SKILL.md, the *Angles and torque* index bullet** (FINAL commit). It
   gains the reason: "`5N*m` is an Energy, not a torque: no angle divisor, and
   work = torque × angle". This fixed G2 there on (b). It stays a one-entry
   index line ending `→ angles_and_torque.ri`.

The INDEX row needed no change: it was written intent-first, with both goal
phrases and the reason, and hit from the first pass.
