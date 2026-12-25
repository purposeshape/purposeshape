# Dogfooding findings — litter-tray session, 2026-07-14

Nine findings from designing the bottom deck, plus one papercut found during
triage. All investigated by a 7-agent Opus team on 2026-07-14; verdicts and
fix tasks (filed as reify tasks 5193–5206) below. None had live task
coverage before this session.

## 1. ~~No selective edge fillet~~ — FINDING WAS STALE
3-arg `fillet(solid, edges, radius)` + curated chamfer are wired end-to-end
(compiler → IR → eval → OCCT; tasks #3205/#4360/#4362/#4185; active e2e
`fillet_curated_edges_3205_e2e`). The session was misled by the stale header
of `examples/topology_selectors/fillet_top_edges.ri` (claims the gap still
exists; the same repo's `#[ignore]` prose already says it landed).
→ **5203** fix stale header; **5201** `rounded_box`/`rounded_rect`
convenience primitives; **5202** edge-class selector sugar
(`top_edges`/`bottom_edges`/`vertical_edges`/`concave_edges`/`convex_edges`).
Design follow-up: retry the tray with 3-arg fillets + `concave_edges`.

## 2. Intermediates flood the viewport — default-hide rule EXISTS but is doubly dead
Leo remembered right. `autoViewGenerator.ts:56` hide rule matches
`Solid|Surface|Curve` but the emitted type string is `"Geometry"`
(`ty.rs:601`) — regex never matches; and meshes key on sibling
`kind:"realization"` nodes (#4954 two-node shape) that the `let` rule never
touches — only `aux` realizations get `default_visible=false`
(`engine.rs:5039-5053`). `DisplayOutput` routes but doesn't suppress.
Decision: intermediates default **hidden**; DisplayOutput = explicit routing.
→ **5195**.

## 3. Rigid mass-properties fail — GUI-PATH-ONLY + a masking diagnostic bug
CLI `reify eval` computes the exact same file fine (mass 1.407 kg, full MoI).
The GUI session (loaded via debug `open_file` → `update_source`) leaves the
cells Undef — likely the same identity seam as finding 4; re-test after 5193.
Separately: "op contract failed (OpContractViolation)" is a misattribution —
`record_op_contract_failures` re-evals kernel-query cells through a
kernel-less evaluator and overwrites the true cause (gap explicitly deferred
by #4323). → **5194** (GUI path, depends on 5193), **5197** (KernelQueryFailed
undef cause; refuse-loudly policy on invalid BREPs, no silent healing).

## 4. Diagnostics cite the wrong file after debug open
Debug-MCP `open_file`/`load_fixture` funnel through `update_source`
(`debug_server.rs:1372`), which deliberately preserves the previous file's
`module_name`/`file_path` (per #3370) — new content evaluates under the old
identity; diagnostics mislabel AND jump-to-error activates the stale tab.
Normal File>Open is unaffected (`load_file` path). → **5193** (swap to
`load_file` + shared open-helper so the two paths can't drift again).

## 5. Primitive anchoring: 3 conventions, documented nowhere user-facing
box/sphere/torus centred at origin; cylinder/cone (and tube?) base at z=0;
wedge min-corner at origin. `box_centered`/`cylinder_centered` exist (#4159)
with **0 usages** — undiscoverable; ~46 `translate(primitive())`
hand-centering workarounds in corpus. Decision: document, don't unify.
→ **5204** (chunk anchor table + surface the `*_centered` variants).

## 6. 57 warnings on a healthy model — internal bookkeeping on the designer channel
"topology correspondence dropped" = expected signature of overlapping
`union_all` seams; "tied local_index at 0 and 0" fires with equal indices
where no shuffle is even possible (missing `idx_i != idx_j` guard;
`local_index` is per-primitive-relative so unions mass-produce collisions);
and none of it matters when the design has zero consuming selectors.
→ **5196** (guard + selector-consumption gating + Info downgrade +
per-realization summarization; includes checking persistent-naming-v2 intent
on group-unique indices).

## 7. Float display noise
Real 1-ulp artifacts of SI-canonical storage (0.0064 m × 1000 =
6.3999999999999995), printed shortest-round-trip with no rounding
(`format_display_number`, `value.rs:2753`). 12 sig figs cleans all observed
values. → **5198**.

## 8. Unit display gaps
`to_display_units` (`dimension.rs:424`) covers 6 dimensions, literal `"SI"`
fallback for everything else (density, pressure…); CLI uses a different
formatter (raw SI + composed dimension symbols); no auto-scaling or display
preference. → **5198** (mechanical: rounding + composed base-unit fallback +
constraint pretty-print `material[density]` → `material.density`);
**5199** GUI per-cell unit picker; **5200** source-level preference design
(depends on 5199).

## 9. `structure` vs `structure def` canon drift (corrected)
`def` is optional for structure/occurrence only; **`enum def`/`trait def` do
not exist** (bare is correct there — original finding was wrong on that).
Both structure forms are equal-status; corpus ~76% def / 24% bare;
bracket.ri (de-facto canonical example) is bare; sidecar prompt also teaches
`&& || !` where canon is `and/or/not`. Decision: `structure def` canonical,
keep alias, no deprecation warning. → **5205**.

## 10. OCCT STEP chatter in `reify eval` stdout (new, found during triage)
"Statistics on Transfer (Write)" banner + ANSI codes from the OCCT STEP
writer pollute eval output between diagnostics and cell values. → **5206**.

---
Design-session by-products: bottom deck mass 1.407 kg PETG (CLI-verified),
centroid z = 21.5 mm, capacity ≈ 7.05 L. Module-decl warning: the file wants
`module bottom_deck` at top (W_MODULE_DECL_MISSING) — fixed in the restored v1.

## Addendum — v2 selector testbed (same day, after task filing)

**Finding 1 verdict FLIPPED BACK.** Rewriting the tray with 3-arg fillets +
`edges_parallel_to`/`edges_at_height` (bottom_deck_v2_selectors.ri) fails in
the production pipeline on a fresh build containing all the landed commits:
- CLI: 6× "curated edge selection is not yet available on the current build
  pipeline … [edge selector evaluated to Undef]" (error text still cites
  4360/4358 as pending — they're done) + unresolvable GeomRef::Sub/Step.
- GUI: SILENT — determined geometry handles, zero diagnostics, zero kernel
  dispatches, sharp-cornered blanks in the viewport.
The green e2e (`fillet_curated_edges_3205_e2e`) enters through a different
seam than .ri-source compile. Classic phantom capability. → **5208** (high).
Fallout: 5202 now depends on 5208; 5201 amended to boolean-compose lowering;
5203 (already done+merged within the hour!) now overstates capability — its
header re-truing folded into 5208's scope. Working v1 restored as
bottom_deck.ri (now with `module bottom_deck`); v2 kept as the 5208 repro.

## 11. Watcher evaluates mid-write on non-atomic writes (new)
`printf > f; cat >> f` left the engine holding just "module bottom_deck" with
no re-fire on the append and no diagnostic; manual open_file recovered.
→ **5209** (debounce + re-read/self-heal).

## 12. `rotate()` docs drift + orientation type-inference papercut (new)
stdlib.md documents `rotate(geo, axis, angle)` (3-arg); reality is 2-arg
(geo, Orientation) or 5-arg unpacked (geo, ax, ay, az, angle). And
`orient_identity()` in sub placement warns "cannot infer return type of
zero-arg function, defaulting to Real" on every eval. Folded into the docs
sweep (5204 covers stdlib doc accuracy) — flag both to its implementer.

## 13. GUI segfaults on the split assembly; CLI evaluates it fine (new)
bottom_deck_split.ri (two posed instances of a heavy-CSG Rigid half, one
rotated 180° via orient_axis_angle placement) briefly RENDERS both exploded
halves, then reify-gui dies with SIGSEGV — post-first-render pass. Fresh
launch and open_file both crash; `reify eval` is clean (0.761 kg/half).
The earlier silent GUI death (watcher-reloading the v2 selector file) may be
a second trigger of the same fragility. Minimal untested probe:
probe_asm.ri (two 20mm boxes, one rotated sub). → **5211** (high,
already claimed by the orchestrator).

## 14. Pattern-scale booleans: sieve floor is >10min even in release CLI (new)
Top-deck sieve, Ø3mm holes on 5mm hex pitch = 4,602 holes via two
linear_pattern_2d grids. Ladder: 33 holes ≈ 1s; 1,157 holes = 297s;
4,602 > 600s (full run pending at the time; re-measured 2026-07-21 — see
the addendum below: now completes in ~100s). GUI (debug build) = no
iteration at all.
Levers: single-pass BOPAlgo, manifold/OpenVDB kernel routing (already in
workspace!), native perforate op, progress+cancel. Bonus defect: pattern
direction/spacing args are BARE unitless numbers (mm implied) — violates
the always-units principle. → **5213** (high).

## Addendum — 4,602-hole sieve re-measurement after single-pass fuse (2026-07-21)

**Method.** Re-measured on the **release** CLI (`cargo build --release -p
reify-cli`) using the **flat single-grid perforating sieve**
(`examples/perforated_plate.ri`, scaled — added by 5213), NOT
`designs/litter_tray/top_deck.ri`: the latter's nested
`difference(difference(fillet…), union_all(pattern))` silently no-ops the
holes (byte-identical STEP output / mass across 33..4,602 holes) — a
by-product correctness bug found during this re-measurement and filed
separately as → **5318**. Each ladder rung is a scaled copy of the flat
sieve (two interleaved `linear_pattern_2d` grids, same 10mm pitch / Ø4mm
holes as the original, grid instance counts scaled to hit each rung);
holes are STEP-verified per rung via `grep -c CYLINDRICAL_SURFACE
out.step`, which lands EXACTLY on the hole count at every rung below —
proof the cut actually perforated, unlike top_deck.ri's no-op.

**Ladder (first-hand, this session).** `/usr/bin/time -v reify build
sieve_N.ri -o out.step`; wall-clock and CPU (user+sys) time both shown —
the host ran under heavy concurrent load during measurement (`uptime`
load average ≈114 on a 32-core box), which inflates wall-clock at the
smaller/faster rungs relative to CPU time:

| holes | wall-clock | CPU (user+sys) | STEP CYLINDRICAL_SURFACE | prior single-pass run (task 5317) |
|---|---|---|---|---|
| 33    | 1.38s   | 0.32s  | 33 (verified)    | 0.5s |
| 301   | 5.33s   | 2.07s  | 301 (verified)   | 1.8s (rung "300") |
| 1,157 | 28.48s  | 9.59s  | 1,157 (verified) | 9.6s |
| 4,589 | 100.38s | 99.92s | 4,589 (verified) | 121.6s (rung "4590") |

CPU time reproduces the prior single-pass run's figures closely at every
rung (0.32↔0.5, 2.07↔1.8, 9.59↔9.6, 99.92↔121.6) despite the wall-clock
noise from host contention — the largest rung runs long enough to
saturate a core and wall-clock converges to CPU time (100.38s vs 99.92s).
This first-hand re-measurement confirms the prior run's headline: **the
full ~4,600-hole sieve now completes in well under two minutes**, where
it previously never completed.

**vs. finding #14's pairwise baseline** (pre-5213, pairwise BOPAlgo):
33 holes ≈ 1s (unchanged at this tiny scale — fixed overhead dominates);
**1,157 holes: 297s → 9.59s CPU / 28.48s wall (≈31×/≈10× faster)**;
**4,602 holes: >600s, never completed → completes at 4,589 holes in
99.92s CPU / 100.38s wall.** 5213's single-pass n-ary fuse (Lever 1)
delivered the speedup finding #14 hoped for on the FUSE; see the
go/no-go verdict below for what it did and didn't fix end-to-end.

**Verdict.** Lever 1 (5213's single-pass n-ary fuse) fixed the pattern
**fuse** to ~linear, but the end-to-end `difference(base,
union_all(pattern))` **cut** stays **superlinear** in OCCT. This
session's own data show it directly: CPU time between the two largest
rungs (1,157→4,589 holes, 3.97× more holes) grew 9.59s→99.92s (10.4×
more time) — a local exponent ln(10.4)/ln(3.97) ≈ 1.7, consistent with
the ~O(N^1.8–2) characterization already on record (task 5317) and well
above linear (which would predict ~4×, not ~10×, time for 4× the holes;
the smaller rungs show a lower apparent exponent because fixed per-run
overhead, ~0.3s of process/parse startup, dominates at low N and
flattens the curve). ~100s (this session) / ~121.6s (prior run) at
~4,600 holes, compounded by superlinear growth as designs get denser, is
OUTSIDE interactive range for dense-pattern design work ⇒ **Lever 1
alone is INSUFFICIENT.**

**GO on the narrow Lever-2 slice** — route selector-free
`difference(base, union_all(pattern…))` to Manifold's already-linked
`batch_difference` (near-linear in tool count; bypasses both the
superlinear OCCT cut and the incomplete Manifold attribute/selector-
provenance substrate, since selector-free tool bodies hit Manifold's
benign `Discarded` no-op rather than needing 4263/4636) — filed as
→ **5317**.

**Lever 3 (native perforate/replicate-faces): DEFERRED/no-go for now.**
`batch_difference` is the lower-cost near-linear path for this workload;
revisit Lever 3 only if Lever 2 proves insufficient.

**Broad general-Manifold mesh-boolean production route: separate
deferred bookmark**, unaffected by this verdict — → **5220** (gated on
the narrow slice above plus the Manifold provenance substrate, 4263 /
4636).

**By-product correctness bug found during this re-measurement**
(independent of the timing question): top_deck.ri's holes silently
vanish via a nested `difference(difference(fillet…),
union_all(pattern))` no-op — → **5318**.

No new follow-up tasks were filed by this milestone — 5317, 5220 and
5318 all already existed before this addendum was written; this
addendum is the canonical doc record of the decision that authorized
them.

---
Split-joint design (agreed with Leo): shiplap-family → "pinwheel 45° scarf"
floor seam flipping direction at y=0 ⇒ IDENTICAL halves (print 2, rotate one
180°); walls/rim butt with glue gap; full-height exterior screw tabs land in
1mm registration recesses; one M3×8 per side into heat-set inserts in the
lower wall; PU/epoxy + interior sealant bead. Constraint system caught a
real error during authoring (insert pocket vs 6.4mm wall → widened ledge to
5mm, shortened insert to 4mm). Halves: 258×263mm footprint (fits U1 bed),
0.761 kg each, CLI-verified.

---

# Retest session, 2026-07-22 (dogfood round 2)

Fresh release CLI + dev GUI built at main 0408733da2 (all round-1 fix
commits ancestors, verified per-task). Retest of every landed fix from
the 07-14 session, plus an 11-probe boundary battery that overturned
5318's premise. New fix tasks filed this session: **5337, 5338, 5339**;
premise corrections pushed into **5214** (in-progress) and **5318**.

## Retest verdicts (round-1 fixes)

| Task | Verdict | Evidence |
|---|---|---|
| 5193/5209 watcher + identity | **PASS** | non-atomic `printf >`+`cat >>` write on the watched file: engine ends holding full content, no diagnostics, no stuck partial |
| 5194 GUI mass props | **PASS at its seam; two sibling seams broken** | via `open_file`: mass 1.40705 kg, centroid z 21.508 mm, MoI positive ✓. But argv-launch load AND watcher-reload leave mass/centroid/moi_principal Undef (capacity computes) → **5338** |
| 5198 display fixes | **PASS (GUI channel)** | `lower_wall 6.4`, `1270 kg·m^-3`, constraint pretty-print `material.density > 0 kg·m^-3` ✓. CLI eval channel deliberately untouched: still raw SI + full float noise (`0.0063999999999999994 m`) — scope decision, noted not re-filed. Near-zero values escape rounding (centroid x = `0.000000000000386564423998`) → **5339** |
| 5201 rounded_box | **LANDED** | `examples/litter_tray.ri` (the fix's own example adopts this design's footprint); not yet exercised in the tray rewrite — deferred until 5208 lands so corner+edge strategy can be chosen once |
| 5211 GUI segfault | **FAIL — phantom observable** | kernel IsNull guards ARE in the binary (106fe26c ancestor), yet `open_file bottom_deck_split.ri` still kills the GUI in ~6s, exit 139, 3/3 repro. gdb: **stack overflow in recursive `compile_expr`** (fault at entry of `compile_expr_guarded_with_expected`, expr.rs:1332, on `tokio-rt-worker`) — the file's 9-level inline geometry expression blows the 2MB tokio worker stack in the debug build; CLI is clean because it compiles on the 8MB main thread. 5211's OCCT hardening fixed an adjacent hazard; its stated observable was never verified e2e → **5337** (high) |
| 5213 single-pass fuse | **LANDED but see #17** | prior "timing ladder" measurements below were fusing *scattered* tools (units bug) — the flat-sieve 07-21 addendum (unit-ful spacings) remains the only valid pre-existing perf data |
| 5208 curated fillets | **still broken, unchanged** | same 6 errors, same stale message citing 4360/4358; retest note + repro-file fix appended to the task |
| 5195/5196/5197/5206 | still open as expected | 57-warning topology noise still present on healthy models; STEP chatter still pollutes eval stdout |

## 17. Bare pattern spacings are read as SI METRES — 5318's premise was wrong (probe battery)

An 11-probe matrix (base ∈ {flat, filleted, nested-diff, nested-diff+fillet,
let-bound, reassociated} × tool ∈ {single cylinder, pattern, union of 2
patterns} × spacing ∈ {bare, unit-ful}), each verified by exact mass
arithmetic AND per-hole `CYLINDRICAL_SURFACE` census in STEP:

- **Every** bare-spacing probe cuts exactly ONE hole per pattern
  (instances land 10 m apart; only instance[0,0] intersects). The flat
  "control" 5318 believed works fails identically.
- **Every** unit-ful probe cuts ALL holes — including the exact
  `difference(difference(fillet,fillet), union_all(patA,patB))` shape
  5318 blamed (13/13 holes, mass exact to ~1e-7 g).
- Committed as the two-file discriminator pair
  `probe_5318_bare_spacing.ri` / `probe_5318_unit_spacing.ri`
  (identical geometry, only spacings differ) — the bare-spacing arm has
  since been retired, see the task 5356 update below.

**Update (task 5356, after 5214 landed):** 5214 added an eval-layer gate
that REJECTS bare (dimensionless) spacing/offset/origin args to
`linear_pattern_2d`, `linear_pattern`, `arbitrary_pattern`, and `mirror` —
a bare spacing now produces a compile/eval `Error` diagnostic and the op
is dropped, instead of the silent SI-metres mis-cut described above.
`probe_5318_bare_spacing.ri` (which demonstrated the old silent 2/13-hole
behavior) has been retired: its regression intent is now covered by
`crates/reify-eval/tests/pattern_spacing_units_e2e.rs`
(`linear_pattern_2d_bare_spacing_drops_op_with_error`,
`linear_pattern_1d_bare_spacing_drops_op_dimensioned_builds`).
`probe_5318_unit_spacing.ri` (the unit-ful control) remains as a live
dogfood example.

Mechanism (all three seams verified in source): compiler passes spacing
untyped (geometry.rs:1768) → eval wraps raw Value, no dimension check
(geometry_ops.rs:2526) → kernel `extract_f64` = `as_f64()`
(reify-kernel-occt lib.rs:3369): `Real(10.0)` → **10 metres**;
`10mm` → 0.01. Silent at every layer — the canonical silent-default.

Consequences: **5214** premise corrected (was "interpreted as mm",
cosmetic; actually metres, correctness) and bumped to high — updated
mid-flight for its live claimant. **5318** rescoped: nested composition
innocent; residual scope = the boolean pipeline silently dropping
non-intersecting tools (partial cut at 9-tool scale, TOTAL silent no-op
at 4,602-tool scale — a "sieve" that builds hole-free with zero
diagnostics) + a build-path perforation regression test; now depends
on 5214. Old timing "ladders" measured fusing scattered tools, not
cutting holes.

## top_deck.ri fixed and verified (first true perforation)

Pattern calls now pass `nx_a/ny_a` + `hole_pitch`/`2*row_step`
(unit-ful lets, also exercising expression-valued pattern args — no
example covered that). Result: **mass 0.7929944333280107 kg**, matching
0.99724 (solid) − 0.20655 (4,602 Ø3×5mm holes) + 0.00215 (~48 holes
re-plugged by the two Ø26 pads) = 0.7928 kg — the design's pad logic
verified by arithmetic. Eval of the true 4,602-hole nested cut runs
**tens of minutes** (vs 100s for the flat sieve of the same hole count,
vs 12s for the bare no-op) — strengthens 5317's GO (Manifold
batch_difference); exact timing in the build log addendum when it
completes.

## 15. (→5338) Mass-props Undef on argv-launch and watcher-reload GUI load paths — see table row 5194.

## 16. (→5337) GUI SIGSEGV = compiler stack overflow on deep geometry exprs — see table row 5211.

## 18. Module-path enforcement vs design-variant workflow (intended behavior, real friction)

`E_MODULE_PATH_MISMATCH` (task 3977, spec §7.1/§7.2, recently extended
to the CLI entry path) now rejects `bottom_deck_v2_selectors.ri`
declaring `module bottom_deck` — the committed 5208 repro wouldn't even
reach its own bug. Fixed the declaration in-repo. Workflow note: keeping
side-by-side variants of one module (v1/v2/v2_selectors) now requires
renaming the module per variant — fine, but the v1↔v2 diff is noisier.
Also still present: `orient_identity()` in sub placement warns "cannot
infer return type of zero-arg function, defaulting to Real" on every
eval (finding #12's inference half; 5204 covered only the docs half).

## Session tooling notes

- GUI driven end-to-end over the debug MCP (health/open_file/
  engine_state/wait_for_idle/demand_dispatch) — this workflow held up
  well; `wait_for_idle` returning 28ms for a file that then crashes the
  process 6s later means idle ≠ settled for async tessellation/query
  passes (worth remembering when scripting retests).
- gdb -batch over the debug binary + MCP trigger = clean crash-stack
  capture recipe for GUI-native crashes.

## Round-2 completion numbers (post-addendum)

- Fixed top_deck STEP build: **4,616 CYLINDRICAL_SURFACE** (full hole
  field; pad-edge partials account for the delta vs 4,602), geometry+
  export **6:45 wall** (load ~150), peak RSS 674 MB. The ~30-min eval
  wall for the same file is dominated by the Rigid mass-prop kernel
  queries over the 4,616-face solid — mass-props on dense-perforated
  bodies are their own cost center (relevant to 5197/5317 framing).
- Bottom deck grew its mid-span pedestals (Ø20 at ±120, floor→ledge,
  matching the top deck's Ø26 pads): mass 1.45573 kg and capacity
  7.0067 L both match hand arithmetic exactly; constraints all green.
  Base-seam fillet deferred to curated selection (#5208 breadcrumb at
  the impl site).
- Next design steps: port pedestals + hand-slot interface into
  bottom_deck_split.ri (each half gets one pedestal, |x|=120 clears the
  x=0 seam), author the top-deck split (solid seam strip through the
  sieve field), then the fit-test print (one bottom half + sieve coupon
  to tune fit_clearance and hole size).

---

# Retest session, 2026-09-03 (dogfood round 3)

Binary `target/debug/reify` built at main b4766d4f0c (ancestors verified per task:
5337 d453a25c31, 5357 45335a28db, 5208 cfeb81976d, 5201 99ff5be70d, 5338
f93522dbbc, 5339 00500c223e, 5214 92551d18d6, 5195 d34278cffc, 5196
44d45aa4c8). Host under heavy load throughout (merge-queue verify; load 110–225).
Design rulings by Leo this round: hooded finger pockets on the bottom deck,
glue-only top-deck split with internal tabs, ledge_width synced to 5 mm, and a
full rewrite of all three decks to selector-driven fillets. Probes, fixtures and
the working ledger: `/home/leo/.claude/fleet/sessions/dogfood-reify-987649/`.

## Baselines re-measured (cold / warm / warm, values byte-identical across runs)

| file | mass | capacity | eval wall |
|---|---|---|---|
| bottom_deck.ri (round-2 file) | 1.455729562567982 kg (= table) | 7.0067 L (= table) | 3.55 / 3.71 / 3.52 s |
| bottom_deck_split.ri (round-2 file) | 0.7607200616 kg/half (= table) | — | 4.24 / 4.33 / 4.32 s |
| top_deck.ri (round-2 file) | 0.7929944333280107 kg (= table), 4,616 CYLINDRICAL_SURFACE (= table) | — | **eval 453 s (7:33)**, build 409 s (6:49), check 379 s |
| bottom_deck_v2_selectors.ri | 1.5142278520 kg (NEW — it evals) | 6.958 L | 1.33 s |

top_deck eval was "~30 min" on the round-2 binary; now 7.5 min with identical
output. 5317/5220 (Manifold batch_difference) are still pending, so this is not
Lever 2 — unattributed kernel/eval improvement, noted not filed.

## Retest verdicts (fixes landed since 2026-07-22)

| Task | Verdict | Evidence |
|---|---|---|
| 5214 bare spacings → eval error | **PASS** | `probe_5214_bare.ri`: exit 1, `error: linear_pattern_2d: spacing1 argument expects Length, got Int; pass a dimensioned length such as \`5mm\`` (one per axis). Unit-ful control: 10 holes cut, mass 8.784915959694686 g vs hand 8.784915959694688 g. Message names the argument, the type, and the fix — good UX. |
| 5208 curated fillets | **PASS (CLI) / FAIL (GUI)** | CLI: `bottom_deck_v2_selectors.ri` evals with 0 errors, all seven chained 3-arg fillets realized, 1.33 s (was six "curated edge selection is not yet available" errors on 07-22). GUI: the same file via `open_file` (and every other load path) fails with 10 compile errors — finding #22, → **#7256**. |
| 5201 rounded_box | **LANDED but does NOT compose with 5208** | finding #19 (→ #7054) |
| 5196 warning floor | **PASS (CLI + GUI)** | CLI: 0 Warning lines on healthy models; the topology chatter is ONE `info:` summary per realization (was 57 warnings). GUI: 0 Warning-severity topology entries on bottom_deck / the split (Info only). One Warning does remain on every Rigid part — the stale MoI ghost, finding #21. |
| 5195 hidden intermediates | **PASS** | probe_5195_vis.ri (plain `let a`, `let b`, `aux let c`, product `geometry`): mesh_stats lists all four, `viewport_state.meshCount` = 1 — only the DisplayOutput subject is drawn; plain and aux lets behave identically (hidden). Caveat: mesh_stats has no visibility flag (banked on #6752). |
| 5337/5357 GUI SIGSEGV on bottom_deck_split.ri | **PASS ×3** | round-2 `bottom_deck_split.ri` (the 9-level inline expression) opened three times with `bottom_deck.ri` between: settled in 11–14 s each, process alive 30 s after settle, both posed halves rendered (2,986 faces each, bboxes x ±[0.002, 0.260]), 0 compile diagnostics. Was exit 139, 3/3 on 07-22. |
| 5338/5339 mass-props load paths / near-zero rounding | **PASS** (argv launch, open_file, watcher reload) | GUI launched with `bottom_deck.ri` as argv: after settle `engine_state` shows mass 1.45572956257 kg, centroid `point(0, 0, 21.9428391363)`, full inertia tensor, `moi_principal` determined/final, the MoI constraint Satisfied (round 2: all undef). Near-zero centroid components render as `0`, `lower_wall` as `6.4`. The diagnostics list still shows the round-2 "indeterminate: undefined inputs: moi_principal" warning — a stale ghost, finding #21, not a 5338 regression. CLI channel still prints raw near-zero noise — out of 5339's scope by the round-2 ruling. |
| 5197 / 5206 / 5202 / 5318 / 5551 | still open, as expected | instance-scope `note: … (OpContractViolation)` unchanged; OCCT STEP banner + `Step File Name : /tmp/reify_step_…` still on every eval. |

## 19. `rounded_box` is a never-unified 6-body fuse — curated height-selected fillets on it fail (→ combined into #7054)

The 5201 primitive (built for this tray) and the 5208 capability (just made
designer-reachable) do not compose. STEP census: a bare `rounded_box(100,60,20,10)`
exports **50 faces (46 planar) and 88 edges** where the exact prism has 10 and 24;
identical mass to 1e-12. The compiler desugars `rounded_box` to 2 boxes + 4
cylinders left-folded through five `Union`s (geometry.rs:2707 → :1279); the kernel's
`boolean_fuse` returns raw `BRepAlgoAPI_Fuse` output and the workspace contains no
`UnifySameDomain`/`ShapeUpgrade`/`ShapeFix` call at all; `edges_at_height`
(topology_selectors.rs:902) is a pure bbox-z predicate over ALL edges, so it feeds
the coplanar seam edges lying in the top face to `BRepFilletAPI_MakeFillet`, which
aborts: `OCCT make_fillet_edges_with_history: unexpected: BRepFilletAPI_MakeFillet
failed (curated per-edge selection)`, followed by the #5208-signature cascade
(`unresolvable GeomRef::Sub('rim_soft')`…) and `error: all realized bodies are aux;
no product geometry to export` from plain eval. Bisected on the committed v2 file:
swapping only its three blanks to `rounded_box` → FAIL; `aux let`, a self-union, or
unioning pedestals/hoods before the chain → PASS. Intermittent from the designer's
seat (which seams land at the selected height decides). Side effect: a coupon on
`rounded_box` exported 104 KB / 21 planes vs 54 KB / 9 planes on the box +
`edges_parallel_to` blank, and evaluated 2× slower. Workaround adopted in every
rewritten file: box blank + `edges_parallel_to(blank, +Z, 1deg)` corner fillet.
Curator folded the filing into **#7054** (third symptom of "boolean output is never
normalised", with the bare-COMPOUND containment blindness and #6402's BRepKind stamp).

## 20. Rigid sub-instance: `geometry` cell undef at instance scope, MoI undef, mass served unposed (→ amended into #7065)

Minimal fixture `probe_sub_massprops.ri` (20 mm brick, two placed subs): template
scope all defined; `Pair.a.mass` served, `Pair.a.centroid` served but UNPOSED
(#6583), `Pair.a.geometry = undef`, `moment_of_inertia`/`moi_principal` undef with
the #5197 string, and the instance snapshot claims even `mass` is undef. Same
signature on both split assemblies. Third carrier for #7065 (with #6662/#7184 owning
the instance-scope undef class); recorded there, not filed.

## Round-3 design results (all files rewritten to the selector idiom; every mass hand-checked)

| file | what changed | mass | check |
|---|---|---|---|
| bottom_deck.ri v3 | box+`edges_parallel_to` blanks, `edges_at_height` rim/ledge/floor/base chain, ledge 5 mm, Ø20 pedestals at ±120 (base seams caught by the floor fillet), hooded finger pockets in both end walls (60×22 slot at z 36..58, 70×25×57 hood, roof top z 61) | **1.5847031 kg**, capacity **6.7203 L** (hand: 1.5856 kg, Δ 0.9 g of fillet-fill approximation; capacity exact) | green, 1.8 s |
| bottom_deck_split.ri v2 | same body + one pedestal + one hooded pocket per half, fillets BEFORE the seam trims (glue faces stay sharp), scarf cutters parametric in strip_half, declarative `STEPOutput` → bottom_half.step | **0.7955804 kg/half** (hand 0.7956648 from monolithic/2 + tab − recess − insert: Δ 0.09 g) | 23/23 green, 3.1 s; bottom_half.step = 1 solid |
| top_deck.ri v2 | selector shell + rim 1 mm / floor 4 mm / base 1.5 mm fillets BEFORE the punch, then the two grids, pads, slots | **0.7930940 kg**, 4,602 holes (round-2 0.7929944; Δ +0.10 g = the fillet-scheme change, hand +0.1 g) | eval 1,154 s / check 955 s / build 1,010 s (sequential, load ~100–130) — **2.5× the round-2 file at every leg**, finding #23; STEP 1 solid, 4,620 cylinders |
| top_deck_split.ri v1 (NEW) | glue-only pinwheel scarf through a solid seam strip, first columns x 6.25 / 8.75 (1.25-mod-5 phase ⇒ one continuous hex lattice across the seam after the 180° rotation), 44 + 43 columns × 26 rows = **2,262 holes/half** (4,524/tray), one pad + one hand slot per half, chamfered internal overlap tab 36×2.4×30 at z 9.5..39.5 on the +y inner wall (clears the mate's 4 mm floor fillet; 45° underside prints support-free), `STEPOutput` → top_half.step | **0.4010616 kg/half** (hand 0.3982 + tab 2.8 g = 0.4010) | eval 450 s / check 427 s / build 567 s; STEP of the assembly: 2 solids, 4,542 cylinders; `top_half.step` via the declarative output |
| sieve_coupon.ri (NEW) | 60×60×5, Ø3/5 mm hex, 85 holes, `hole_d` swept | 19.044732071756062 g (hand Δ 1.4e-14 g) | green; 85 cylinders in STEP |
| fit_coupon.ri (NEW) | +x+y corner of both decks (bottom z 50..80 with ledge + recess; top z 0..25), `fit_clearance` swept, `FitCheck.penetration = volume(intersection) = 0` exact | 19.43752388617921 g / 29.199596954040036 g (hand Δ 5e-14 / 7e-15) | green; per-structure STEPOutput |

Bed check per bottom half unchanged (258 × 263 mm); top half 239.7 × 254.4 mm.

## 21. Ghost "indeterminate" warning on every Rigid part (→ amended into #6979)

After the mass-property post-process fills `moi_principal`, the constraint panel
reports the MoI constraint Satisfied and the cell is determined/final, yet the
diagnostics list keeps the first-pass `constraint … indeterminate: undefined
inputs: …moi_principal` Warning. #6979's Indeterminate re-check loop flips the
status but discards its diagnostics, so the Warning is never retracted. It is the
round-2 5338 "evidence" signature and it briefly fooled this round's argv-launch
retest. Consequence: a permanent floor of one Warning per Rigid body.

## 22. GUI cannot resolve curated topology selectors at all — 5208's GUI half never landed (→ #7256, high)

`open_file` on the committed 5208 repro (`bottom_deck_v2_selectors.ri`, plain
lets) settles with 10 compile errors: four `fillet(solid, edges, radius): the
edge selector did not resolve to a concrete edge list at the point this fillet
runs … [edge selector evaluated to Undef]` plus the `unresolvable GeomRef::Step`
/ `GeomRef::Sub('hollowed'…)` cascade; `demand_dispatch` shows only the three
blank boxes dispatched and the viewport draws only those. Identical on the
watcher-reload path and with `aux let` intermediates (19 errors on the v3
bottom deck, 33 on the top-deck split). The CLI evaluates every one of these
files clean on the same binary. What 5208 did deliver in the GUI is loudness
(round 1 was silent). Consequence: every selector-driven design — the whole
round-3 rewrite — renders nothing in the GUI until #7256 lands. Leo's ruling:
keep the rewrite; the fit-test print goes from the CLI STEP exports; GUI
screenshots this round come from the round-2 files.

## 23. Fillet-first construction costs 2.5× on the dense boolean (observation → data point on #5317)

The v2 top deck (selector fillets on the shell, then the 4,602-hole punch) takes
1,154 s to eval, 955 s to check and 1,010 s to build, against 453 / 379 / 409 s
for the round-2 file under heavier load, with identical mass and hole census.
OCCT's cut of 4,602 cylinders against a shell carrying toroidal fillet faces is
~2.5× the cut against all-edge-filleted primitives. The order is forced: a height
selector at z = floor or z = 0 after the punch would select every hole rim.

## 24. The GUI wedges on the 4,602-hole deck and starves its own debug bridge (→ amended into #6752)

`open_file` on the round-2 `top_deck.ri` exceeded the MCP tool timeout; one
engine thread then ran at 80–100% for over an hour (35 CPU-min at the 34-minute
mark, RSS cycling 0.8→3.9 GB) while `mesh_stats`, `demand_dispatch`,
`store_state` and `wait_for_idle` blocked and `get_diagnostics` kept returning
the previous file's diagnostics; by the hour mark even `health` stopped
answering within 8 s. No cancel exists. The "poll mesh_stats until stable"
settle recipe cannot tell tessellating from bridge-blocked. Two smaller GUI
findings from the same battery: the viewport's minimum orbit distance is clamped
at 0.5 m, so parts under ~150 mm cannot be framed (→ combined into #6965), and
`mesh_stats` carries no visibility flag (on #6752).

## Session tooling notes (round 3)

- The CLI recipe `export LD_LIBRARY_PATH=/usr/lib/x86_64-linux-gnu:/opt/reify-deps/lib`
  must NEVER be in the shell that runs `scripts/run-gui-dev.sh`: the launcher prepends
  the snap OCCT dir to the caller's path, and with the system dir first the system
  `libtbb.so.12.11` shadows the RUNPATH `tbb-pin` (deps 12.18), so the GUI dies at exec
  with `symbol lookup error: undefined symbol: _ZN3tbb6detail2r127get_thread_reference_vertex…`
  (task 5192's mechanism A″ is defeated by LD_LIBRARY_PATH, which beats DT_RUNPATH).
  Launch with `env -u LD_LIBRARY_PATH WEBKIT_DISABLE_DMABUF_RENDERER=1 REIFY_DEBUG_PORT=<port>
  bash scripts/run-gui-dev.sh …` — the second variable is required on this NVIDIA host
  (Mesa's EGL cannot initialise the GBM device: `Could not create GBM EGL display:
  EGL_NOT_INITIALIZED`, a core dump), which earlier sessions knew and no doc stated.
  This cost the post-landing GUI relaunch ~30 min this round. → **#7254** (filed by the printer session; scrub/pin + orphan-vite teardown).
- `reify check` on a kernel-backed module = a full `build()` + a re-run `check()` (done
  #5748), so it is 4× `eval` on an 85-hole coupon and 6.3 min on the 4,602-hole deck.
  Iterate with `eval`; gate with `check`.
- `reify build <file> -o x.step` writes EVERY product body reachable in the file into one
  STEP (both posed halves of a split assembly, 2 solids) with no notice; for one named
  file per structure use a declarative `sub step_out = STEPOutput(subject: geometry,
  path: "…")` and `reify build <file> --out-dir <dir>` (evidence banked on #6648).
- Cross-sub geometry reads come back UNPOSED (#6583, re-confirmed by the fit coupon):
  the mated-position check lifts the top body by hand and gates on
  `volume(intersection(a, b))` — the distance family stays containment-blind on
  boolean bodies (#7054).
- Curator combines can CLOBBER a previous repair: the #7054 combine dropped the O5
  session's restored symptom-2 evidence and paraphrased symptom 3 into a wrong mechanism;
  always `get_task` after `resolve_ticket` and rewrite the whole record if needed.
- A fused-memory `update_task` that times out may or may not have landed (the #6648
  amendment did NOT; the #7065 one did) — read back before resending.

## Addendum — task 5317: the Manifold batch-difference route on the release CLI (2026-12-24)

**What changed.** `difference(x, union_all(..))` (inline, or through one geometry
let) and `difference(x, <pattern>)` now compile to ONE
`CompiledGeometryOp::BatchDifference`, which every BooleanDifference kernel
executes as one op: Manifold in one `batch_difference` call, OCCT as one n-ary
fuse of the tools plus one cut, OpenVDB and Fidget as one difference per tool.
`reify build -o x.stl|3mf` acquires Manifold for it, so
the cut runs as `manifold::batch_difference` (not `-o x.obj`: Manifold has no OBJ
exporter, so an OBJ build keeps main's route). OCCT keeps its BRep cut for STEP.

**Scope.** Only modules that pass `module_routes_batch_difference_to_manifold`
(reify-cli `module_capabilities.rs`) take the Manifold route. A module passes when
its batch difference is the last op of its realization, the module holds no plain
boolean, every operand is in-realization, and nothing queries the batch
realization. The batch difference's template must also be the module's only
geometry-bearing template, and it must never be instanced as a `sub`: export
places sub bodies and compounds several bodies on the owning kernel, which
Manifold cannot do. So assemblies and multi-part files holding a perforated part
stay on OCCT. Every other module, every STEP build, Mode (B) `: Output` exports,
`reify check` / `eval` and the GUI stay on OCCT. The general mesh-boolean route
is still #5220.

**Method.** The release CLI was built from the task/5317 branch tip
`71450749b491` ("feat(cli): reify build acquires Manifold for a gated
batch-difference module (step-10, GREEN)"); that sha changes when the branch is
rebased. The scratch sieves were flat plates minus `union_all` of two interleaved
`linear_pattern_2d` grids of Ø4 mm through-holes on a 10 mm pitch (a×b + (a−1)×(b−1)
holes), so every rung passes the gate. Each rung was timed with `/usr/bin/time -v`,
once per route: `-o out.stl --verbose`, which printed `kernel: manifold, repr:
Mesh` at every rung, and `-o out.step`, the OCCT batch-cut arm, which printed
`kernel: occt`. OCCT's own STL path is unreachable in the shipped CLI (#6104),
so STEP is the honest OCCT baseline for the cut. Host: 32 cores, load average
137 at the start falling to 77 by the last rung (2026-12-24 16:21–16:24Z). CPU
is user+sys.

| holes | STL (Manifold) wall | STL CPU | STL triangles | STEP (OCCT) wall | STEP CPU | STEP CYLINDRICAL_SURFACE |
|---|---|---|---|---|---|---|
| 33    | 0.45s  | 0.48s  | 3,580   | 0.57s   | 0.84s   | 33 |
| 313   | 1.77s  | 1.90s  | 33,816  | 2.54s   | 3.11s   | 313 |
| 1,152 | 5.47s  | 5.97s  | 124,428 | 11.65s  | 13.27s  | 1,152 |
| 4,608 | 25.23s | 42.34s | 497,676 | 103.93s | 167.17s | 4,608 |

A repeat of the top two STL rungs at load ≈71 gave 4.12s / 6.33s CPU (1,152) and
27.15s / 48.17s CPU (4,608).

**Correctness at every rung.** Each STL is one closed, consistently oriented body
(every edge is shared by exactly two facets in opposite directions) whose extent
is the plate's. Its enclosed volume is +0.14 %, +0.24 %, +0.28 % and +0.30 % over
the exact plate-minus-holes volume, the expected sign and size for inscribed hole
polygons. Each STEP carries exactly one cylindrical face per hole.

**Scaling.** Between the two largest rungs (4× the holes), the OCCT STEP column
grows with local exponent 1.58 wall / 1.83 CPU, the superlinear cut already on
record. The Manifold STL column grows with exponent 1.10 wall / 1.41 CPU (repeat:
1.36 / 1.46). It is 3.5–4.1× faster than OCCT at 4,608 holes, but **not clearly
linear** above ~1,000 holes. A decomposition sample (grid A alone, no boolean, to
STL: 600 → 2,352 holes, 1.77s → 6.17s CPU, exponent 0.91) shows that pattern
construction, tessellation and STL writing for one grid stay linear and small.
Grid B goes through the same stages, so the super-linear share lies in what
follows: the Manifold ingest of the tessellated operands, `batch_difference`
itself, or the export of the result. Which of these it is has not been measured;
it is reported as a finding on task 5317.

## Addendum — task 12856: where the Manifold STL route's above-linear time goes (2026-12-25)

This section answers the open question at the end of the task-5317 addendum's
Scaling paragraph: which of the Manifold ingest of the tessellated operands,
`batch_difference` itself, or the export of the result carries the super-linear
share of the STL route. The task-5317 addendum above is left as it was
written. This first part is the unsampled timing ladder; the attribution
follows below it.

**Method.** The measured binary is `target/release/reify`, built with
`cargo build --release -p reify-cli` (8m05s) from branch HEAD `3a263bcbe34`
("Early-start base: merge task 5317 (dependency) at d0c6e63d571f"), written
2026-12-25 02:58:00Z, 44,880,792 bytes. That HEAD carries the task/5317 tip
`d0c6e63d571` ("amend(5317): G4 is the only guard for a sibling-let operand,
not defence in depth"), a sha that changes when that branch is rebased. The
binary links manifold-csg 0.3.0 over manifold-csg-sys 3.5.101 (the `Cargo.lock`
pins on that HEAD), which names the Manifold that was measured and, unlike the
shas, stays meaningful after a rebase. A
binary built before the route landed fails the sieves with the #6104
"dispatcher named target kernel 'manifold' not present" internal error and
prints `kernel: occt`, so the binary was rebuilt and smoke-tested first:
`examples/perforated_plate.ri` printed `PerforatedPlate#realization[0]:
kernel: manifold, repr: Mesh`. The sieves are `examples/perforated_plate.ri`
scaled. Rung (a, b) is a plate of 10a × 10b × 4 mm minus `union_all` of two
`linear_pattern_2d` grids of Ø4 mm through-holes (cylinder radius 2 mm, height
12 mm, shifted down 6 mm) on a 10 mm pitch: grid A is a × b holes with its
base instance at (−5(a−1), −5(b−1)) mm, grid B is (a−1) × (b−1) holes offset
5 mm in x and y, so a×b + (a−1)×(b−1) holes in all. The four rungs are
(3, 7) = 33, (13, 13) = 313, (25, 24) = 1,152 and (49, 48) = 4,608 holes, the
same hole counts and grid-A decompositions (25 × 24 and 49 × 48) as the
task-5317 ladder. Each sieve is one module whose single `structure def Sieve`
holds one inline `let plate = difference(box(..), union_all(linear_pattern_2d(..),
linear_pattern_2d(..)))`, with integer counts and every spacing carrying a
unit (a bare number reads as metres, #5318). All four printed `kernel:
manifold, repr: Mesh`, so every rung passes
`module_routes_batch_difference_to_manifold`. Each rung was timed five times
with `/usr/bin/time -v reify build sieve_N.ri -o out.stl --verbose`, one run at
a time, the four rungs interleaved in each of five rounds so that load drift
falls on every rung alike. Every figure below is the median of those five
runs. CPU is user + sys.

The host is a 32-core machine that was not idle: the 1-minute load average
read 201 when the session started, 124 when the release build ended, and
stayed between 114 and 162 across all twenty runs. It never dropped below
32, so no extra low-load repeat was possible. CPU time is therefore the
scaling metric. Wall time is indicative only: at 1,152 holes the five wall
times span 5.4 s to 18.0 s while their CPU times span 4.8 s to 6.1 s, and at
4,608 holes the wall spans 29.6 s to 73.3 s against a CPU span of 37.7 s to
41.3 s.

| holes | (a, b) | median wall | median CPU | max RSS | triangles | load range | local CPU exponent |
|---|---|---|---|---|---|---|---|
| 33    | (3, 7)   | 1.25s  | 0.41s  | 70 MB  | 3,576   | 114–160 | — |
| 313   | (13, 13) | 3.35s  | 1.57s  | 119 MB | 33,816  | 114–162 | 0.60 |
| 1,152 | (25, 24) | 11.44s | 5.86s  | 261 MB | 124,428 | 116–162 | 1.01 |
| 4,608 | (49, 48) | 42.60s | 39.01s | 833 MB | 497,676 | 114–160 | **1.37** |

Each local CPU exponent is log(t_hi / t_lo) / log(N_hi / N_lo) against the row
above it. The wall exponents between the same rungs are 0.44, 0.94 and 0.95,
but the per-round wall exponent between 1,152 and 4,608 holes runs from 0.77
to 1.48, which is load noise rather than a measurement. The per-round CPU
exponent between 1,152 and 4,608 holes is steady: 1.43, 1.49, 1.36, 1.36,
1.36. The 0.60 below 313 holes is a fixed per-process cost that does not
grow with the hole count (the first gdb sample of a 313-hole run, taken while
setting up the profile below, was inside the stdlib compile); this section
does not size it. So the route is linear up to about 1,000
holes and **above-linear from 1,152 to 4,608 holes, with a local CPU exponent
of 1.37 (1.36–1.49 per round)**. That reproduces the task-5317 figure (1.41,
repeat 1.46) on a rebuilt binary, and it sits well above the 0.91 that
the grid-A-only decomposition gave. The triangle counts are exactly 108·N + 12
at every rung, the 33-hole rung included (108 × 33 + 12 = 3,576), and from 313
up they match the task-5317 ladder exactly (33,816, 124,428, 497,676); the
33-hole rung differs from the 5317 figure of 3,580, probably because this
3 × 7 sieve is not the 33-hole shape used there (that shape was not checked).

**Correctness at every rung.** Each STL is one closed, consistently oriented
body: every directed edge is used by exactly one facet and its reverse by
exactly one other, no facet repeats a vertex, and the facets form a single
edge-connected component. The extents are exactly 30 × 70 × 4, 130 × 130 × 4,
250 × 240 × 4 and 490 × 480 × 4 mm. The enclosed volume is +0.24 %, +0.29 %,
+0.31 % and +0.32 % over the exact plate-minus-holes volume
10a·10b·4 − N·π·2²·4 mm³, the expected sign and size for inscribed hole
polygons, and the same sign and size as the task-5317 ladder's +0.14 % to
+0.30 %. The predicates are a
stdlib Python reimplementation of `reify-test-support`'s `stl_bytes` helpers
(exact f32-bit welding), run on the file each timing round wrote.

**Sampling method.** `perf` cannot run for a dispatched agent on this host
(`perf_event_paranoid` reads 4, and `sudo -n` is refused under
no-new-privileges), so the profile is a gdb stack-sampling profile. The sieve
build is launched with an `LD_PRELOAD` shim whose constructor calls
`prctl(PR_SET_PTRACER, PR_SET_PTRACER_ANY)`, which lets a separate
`gdb -batch -p PID -ex 'thread apply all bt 40' -ex detach` attach to the
unprivileged child. A driver captures the child's pid at launch and repeats
that attach, one stack dump of every thread per sample, until the child
exits. A gdb attach took a median of 2.5 s on the 313-hole rung (1.8–3.8 s over
7 samples), and per-run medians of 3.2–4.8 s at 4,608 holes and 3.4–7.4 s at
1,152, at load 122–238. That gives 43–62 samples per 4,608-hole run and 9–16
per 1,152-hole run. Attaching stops every thread, so a sampled run's wall time
is inflated: 215–244 s against the 42.6 s unsampled median at 4,608 holes, and
42–77 s against 11.4 s at 1,152. A sample still lands in the same function it
would have without the attach, so every second below is a sample share times
the unsampled median of step 1, never a sampled run's own time. Eight sampled
runs were taken, three at 4,608 holes and five at 1,152, one at a time, and
all eight exited 0 and printed `kernel: manifold, repr: Mesh`; none was
discarded. A ninth, on the 313-hole rung, only validated the tooling and is not
counted.

Each sample is classified by its stacks. The main thread's stack gives WALL
attribution, because it parks in a TBB or OCCT wait under the frame that
launched the work. Every thread that is not parked (frame #0 not a futex,
`sched_yield`, `epoll` or TBB scheduler leaf) gives CPU attribution, and a
bucket's CPU share is its share of those running thread-stacks. A stack maps
to the first bucket that matches, with the manifold boolean frames checked
first (`Boolean3`, `CsgOpNode`, `Face2Tri`, `EarClip`, `SimplifyTopology`), so
the lazily forced boolean counts as boolean wherever it is forced from. A
worker stack with no bucket-specific frame takes the main thread's bucket for
that sample. The patterns were checked against the raw stacks of a 313-hole and
a 1,152-hole run; at 4,608 holes none of the 153 main-thread samples is
"other" and none is unclassified engine glue. The release binary carries
symbols but no line tables, so frames are named at function level.

**Attribution at 1,152 and 4,608 holes.** 64 main-thread samples and 86 running
thread-stacks at 1,152 holes (runs of 14, 9, 16, 15 and 10 samples); 153 and
281 at 4,608 holes (runs of 62, 48 and 43). CPU seconds are the bucket's share
of running thread-stacks times the step-1 median CPU (5.86 s and 39.01 s). The
excess is t(4,608) − 4·t(1,152) in CPU seconds: 39.01 − 4 × 5.86 = 15.57 s in
total. The local exponent is log(t4608 / t1152) / log 4. A bucket with no
sample at a rung carries the rule-of-three bound, 3 / N of the running
thread-stacks: at most 3.5 % at 1,152 holes (0.20 s) and 1.1 % at 4,608 holes
(0.42 s).

| bucket | share at 4,608 (main / CPU) | CPU s at 1,152 | CPU s at 4,608 | local exponent | share of excess |
|---|---|---|---|---|---|
| boolean: face re-triangulation (Face2Tri / EarClip) | 28.8 % / 53.4 % | 0.55 | 20.82 | **2.63** | **120 %** (18.64 s) |
| boolean: intersection / collider | 2.0 % / 1.1 % | 0.48 | 0.42 | −0.10 | −10 % |
| boolean: result assembly | 4.6 % / 2.8 % | 0.55 | 1.11 | 0.51 | −7 % |
| boolean: simplify (DedupeEdges, CollapseEdge) | 6.5 % / 14.2 % | 1.43 | 5.55 | 0.98 | −1 % |
| attribute propagation | 0.7 % / 0.4 % | 0 (≤ 0.20) | 0.14 | — | −4 % to +1 % |
| export | 1.3 % / 0.0 % | 0 (≤ 0.20) | 0 (≤ 0.42) | — | −5 % to +3 % |
| Manifold ingest | 3.9 % / 1.1 % | 0.14 | 0.42 | 0.81 | −1 % |
| mesh mint / weld | 2.6 % / 1.4 % | 0.14 | 0.56 | 1.01 | 0 % |
| OCCT tessellation | 38.6 % / 20.6 % | 1.91 | 8.05 | 1.04 | 3 % |
| OCCT construction | 10.5 % / 5.0 % | 0.34 | 1.94 | 1.26 (5 and 14 stacks) | 4 % |
| frontend (read, parse, compile) | 0.7 % / 0.0 % | 0.34 | 0 (≤ 0.42) | — (fixed cost) | −9 % to −6 % |
| engine glue, other | 0 % / 0 % | 0 | 0 | — | 0 % |
| total | 100 % / 100 % | 5.86 | 39.01 | 1.37 | 100 % (15.57 s) |

A row with no sample at a rung is not a measured zero. Its CPU cell shows 0 with
the rule-of-three bound beside it, and its share of excess is the range that
bound allows, taken from t(4,608) − 4·t(1,152) with each unsampled figure
anywhere between 0 and its bound. That is why attribute propagation, export and
the frontend row carry ranges, and the rows with samples at both rungs carry
a point share.

The task's three named groups are roll-ups of those rows. Ingest (OCCT
tessellation + mint/weld + Manifold ingest) goes 2.18 s → 9.02 s of CPU, local
exponent 1.02, and carries 2 % of the excess. batch_difference (the four
boolean rows) goes 3.00 s → 27.90 s, exponent 1.61, and carries 102 % of the
excess (15.91 s); inside it, the re-triangulation row alone goes 0.55 s →
20.82 s while the other three boolean rows together go 2.46 s → 7.08 s,
exponent 0.76. Export is two main-thread samples inside the blocking
`std::fs::write` of the 25 MB file and no CPU sample at either rung. Attribute
propagation, which runs `to_meshgl64`, `correlate_facets` and one
`record_result_face` per result facet, got one sample at 4,608 holes, about
0.14 s. OCCT construction is inside the measured window and is not the
above-linear part, though its 5- and 14-stack counts cannot fix its exponent
better than between about 0.2 and 2.4 (95 % Poisson limits). The rows other than re-triangulation sum to
−3.07 s of excess, which is a mix of sampling noise and fixed costs: a cost
that does not grow with the hole count contributes −3c to t(4,608) − 4·t(1,152)
(the frontend row alone is −1.36 s). With re-triangulation removed, the rest of
the route goes 5.31 s → 18.19 s of CPU, exponent 0.89.

**The hot function.** Every one of the 64 main-thread samples that sit in the
boolean at 4,608 holes (and all 17 at 1,152) has the same outer frames:
`ManifoldKernel::propagate_attributes` → `manifold_csg::Manifold::is_empty` →
`manifold::Manifold::IsEmpty` → `GetCsgLeafNode` → `CsgOpNode::ToLeafNode` →
`SimpleBoolean` → `Boolean3::Result`. So the lazy CSG tree built by
`batch_difference` is forced by the attribute hook's `is_empty()`, not by the
`batch_difference` call and not by the export, and a profile that booked time
by Rust call site would have charged the boolean to attribute propagation.
Inside it, 44 of the 64 sit in `Manifold::Impl::Face2Tri`, which runs a TBB
`for_each` over the result's faces, one task per face
(`TriangulateIdxHalfedges`), 10 sit in simplification (`DedupeEdges`,
`CollapseEdge`; one of them under `BatchUnion`), 7 are in the rest of
`Boolean3::Result`, and only 3 are in the `Boolean3` constructor (the
intersection). Of the
150 running thread-stacks in the re-triangulation bucket at 4,608 holes, the
innermost frame is `EarClip::Triangulate` in 84 (reached from
`TriangulateIdxHalfedges`, with its helpers inlined), the `QueryTwoDTree` ear
test of `EarClip::Vert::EarCost`, called from `EarClip::ProcessEar`, in 39,
`EarClip::ProcessEar` itself in 4, `AssembleHalfedges` in 2, and glibc
`malloc` / `free` internals (`malloc_consolidate`, `_int_malloc`,
`unlink_chunk`, `_int_free`) in about 17. So the above-linear time is Manifold's
ear-clipping triangulation of the polygon faces that the boolean produces. That
the faces concerned are the plate's two large faces, each crossed by thousands
of hole loops, and that hole-loop bridging is what makes ear clipping
super-linear, are the expected reading of the construction but were not
measured here: the stacks show function names, not per-face hole counts.

**Noise.** The re-triangulation share of running thread-stacks varies by run: at
4,608 holes 61.6 %, 65.3 % and 31.0 % (the third run's load average rose from
151 to 238 while it ran), and at 1,152 holes 0 %, 22.7 %, 9.5 %, 8.3 % and 0 %.
Resampling the samples 4,000 times, which treats them as independent and so
gives intervals that are too narrow, puts the re-triangulation CPU exponent at
2.67 with a 90 % interval of 2.09–3.69, its share of the excess at 121 %
(87–151 %), the same exponent from main-thread wall shares at 2.07
(1.58–3.00), and the CPU exponent of everything else at 0.88 (0.68–1.07). The
unsampled CPU spread is 37.7–41.3 s at 4,608 holes and 4.8–6.1 s at 1,152.
CPU shares count a thread as running when gdb finds it in user code, and on an
oversubscribed host a thread may be waiting for a core, so the parallel boolean
phases are over-counted relative to the single-threaded OCCT phases; the
main-thread wall shares, which do not have that bias, put re-triangulation at
28.8 % of the 4,608-hole run and also give a super-linear exponent (2.07,
1.58–3.00; the point estimate sits about 0.6 below the CPU one). The
sampled-attribution scripts, sieves and raw samples are scratch files under
`/tmp`, not committed.

**Lever.** "Near-linear" here means a local CPU exponent of 1.1 or less between
1,152 and 4,608 holes; the route measures 1.37. The excess is carried by one
bucket, the face re-triangulation inside Manifold's boolean
(`Face2Tri` → `TriangulateIdxHalfedges` → `EarClip::Triangulate` and its
`EarCost` ear test): 0.55 s → 20.82 s of CPU, local exponent 2.63 (90 %
interval 2.09–3.69), which is 18.6 s against a total excess of 15.6 s, and
28.8 % of the main thread's samples in the 4,608-hole run, about 12 s of its
wall. Everything else on the route goes 5.31 s → 18.19 s, exponent 0.89
(0.68–1.07): OCCT tessellation 1.04, mint / weld 1.01, Manifold ingest 0.81, the
other boolean stages 0.76 together, export no CPU samples, attribute propagation
about 0.14 s even though its `is_empty()` is the call that forces the lazy
boolean. So, of the three candidates the 5317 addendum listed, the
super-linear share is `batch_difference` itself, not the ingest or the export:
inside its boolean, in the polygon triangulation, and it surfaces at the
attribute hook's first query rather than inside the call.

The measurement names the bucket (the polygon triangulation inside the
boolean), not the cause. The lever the measured bucket points to, given the
construction reading in the hot-function paragraph above, is on the input side
and in reify: pre-refine or tile the base mesh before the Manifold boolean so
that each input triangle of the plate's large faces is cut by O(1) hole loops,
which keeps every per-face `EarClip` job small and the total linear in the hole
count. One piece of indirect support for that reading is the triangle-count
identity above: the output has exactly 108·N + 12 triangles at every rung,
and its constant term of 12 is the triangle count of the box blank. That is
what a triangulation of the plate's faces gives when they carry no vertices
beyond their own corners and hole loops, as an unrefined base would produce,
with each of the two large faces then one polygon with N hole loops. It is not
a measurement of per-face hole counts. The lever would live in the Manifold
kernel's `BatchDifference` arm or its mesh ingest
(`crates/reify-kernel-manifold/src/kernel.rs`). A `manifold-csg-sys` pin bump
is not named: no evidence turned up here that a newer Manifold than 3.5.101
(the measured pin, with manifold-csg 0.3.0) changed the triangulator's hole
handling (one web search found nothing, and upstream's history was not read),
so only a new sampled run at a bumped pin could say.
Taking the re-triangulation row to a linear extrapolation of its 1,152-hole
figure (0.55 s × 4 = 2.2 s) would leave about 20.4 s of CPU at 4,608 holes and
a route exponent of about 0.90; that rests on a 1,152-hole share of 8 running
thread-stacks, so it is an order-of-magnitude statement, and nothing here
tested the lever itself. It would not touch OCCT tessellation, which is
the largest single wall share at 4,608 holes (38.6 %) and is already linear.
It would NOT need any change to `module_routes_batch_difference_to_manifold`
(`crates/reify-cli/src/module_capabilities.rs`), to the #5220 general
mesh-boolean route, or to the export or attribute-propagation code.

The scratch sieves, sampler, classifier and raw samples were not committed and
can be regenerated from the sieve recipe and sampling method above.
