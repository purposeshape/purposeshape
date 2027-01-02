# FEA point supports and point forces (`PointSupport`, `PointForce`)

Tasks #7189 and #8253. The single home of the rationale of the kinds that act
at a coordinate. The stdlib declarations
(`crates/reify-compiler/stdlib/fea_multi_case.ri`) point here, and so do, in
`crates/reify-eval/src/compute_targets/`:

- `node_patch.rs`: the kind-agnostic resolver and the patch weights;
- `point_diagnostics.rs`: the diagnostics every coordinate kind shares;
- `point_support.rs`: what a `PointSupport` restrains;
- `solve_boundary.rs`: what acts on a statically solved body, and the
  `PointForce` assembly.

The sections down to "Off-body points" cover both kinds, except "A patch is a
hinge", which is a support's alone; "Point forces" is a force's alone.

## Surface

```reify
PointSupport(at: point3(20mm, 0mm, 2mm))              // a point
PointSupport(at: point3(20mm, 0mm, 2mm), radius: 3mm) // a patch
```

`at : Point3<Length>` is required; `radius : Length = 0mm`. `PointSupport` is
a `Support`, so it goes anywhere a `List<Support>` does: the `supports`
argument of every `solve_elastic_static` overload, and
`ModalOptions.boundary_conditions`. It mixes freely with the face kinds, whose
`target` is a typed selector:

```reify
let propped = [
    FixedSupport(target: face(beam, "root")),
    PointSupport(at: point3(200mm, 0mm, 5mm)),
    PointSupport(at: point3(200mm, 20mm, 5mm))
]
```

The location lives in a typed field of a distinct support kind, never in a
`target`. Target fields stay set-only (P4 PRD D1); this is the support side of
that PRD's D2 coordinate follow-up (coordinate-target-fea D1). `PointForce` is
the load side:

```reify
PointForce(at: point3(500mm, 25mm, 25mm), force: vec3(0N, 0N, -75N), radius: 10mm)
```

`at : Point3<Length>` and `force : Vector3<Force>` are required;
`radius : Length = 0mm`. It is a `Load`, so it goes in the `loads` of every
`solve_elastic_static` overload and of a `LoadCase`.

## Decoding

`PointSupport` is a variant of the solvers' typed supports decoder
(`compute_targets/stdlib_inputs/supports.rs`), which yields
`SupportSpec::Face(FaceSupportSpec { kind, target })` or
`SupportSpec::Point(PointTarget { at, radius, span })`. The placement read
itself, `at` and `radius`, is
`compute_targets/stdlib_inputs/point_target.rs::decode_point_target`, the one
every coordinate kind shares (#8251). It reads `at` through
`stdlib_inputs::read_point3`, the one strict `Point3<Length>` reader: exactly
three finite `Length` components.

- `radius >= 0` (and finite) is enforced by that Rust decoder, not by a `.ri`
  constraint: a template constraint checks only the template default, so it
  could not refuse a caller's negative radius.
- A malformed field fails the solve through the decoder's one refusal path:
  - A missing `at` or `radius`, an `at` that is not a three-component point, a
    non-finite `at` component, and a negative or non-finite radius are
    `FeaPointTargetFieldInvalid`. The message names `PointSupport #<i>:
    <field>`, with `i` the support's 0-based position in its list (`supports`
    for the static solve, `ModalOptions.boundary_conditions` for modal), and
    the Error is labelled at the support's construction site. From `.ri`
    source the compiler's type check already refuses a `Point2` or `Vector3`
    for `at : Point3<Length>`, so the decoder's arity check is a backstop.
    Its finiteness check is a backstop too: `+`, `-` and `*` give undef for
    a non-finite result, so a `Length` product that overflows is undef and
    reaches the decoder as an unresolved `at` (introduced by #12214).
  - A component or radius that is not a `Length` stays
    `DimensionedArgRejected`.
  - An unresolved (`Undef`) field fails quietly, as every unresolved input
    does.

`PointForce` is a variant of the typed loads decoder
(`compute_targets/stdlib_inputs/loads.rs`), `LoadSpec::PointForce`. Its
placement goes through the same `decode_point_target`, and its `force` through
the sibling `decode_point_vector`, so the rules above hold for it with these
differences:

- A missing `force`, one that is not a three-component vector, and a
  non-finite component are `FeaPointTargetFieldInvalid` too.
- `i` in `PointForce #<i>: <field>` is the item's 0-based position in the whole
  `loads` list, other kinds and omitted items counted.
- A dimensionless or wrong-dimension `force` is refused at **compile time**
  (`ArgTypeMismatch`), so from `.ri` source it never reaches the solve. The
  decoder's `DimensionedArgRejected` is a backstop.
- A `PointForce` with an unresolved field is omitted quietly, as every load is.

## Resolution

A coordinate kind resolves **by coordinate on whichever mesh drives the solve**: the
synthetic box, the modal beam mesh (after P2 promotion, when P2), or the
realized body mesh. The rule lives in `compute_targets/node_patch.rs`
(`patch_nodes`, `check_on_body`, `nearest_node`), which names no kind, so every
coordinate kind resolves the same way. It treats every node of the coordinates
it is given alike, corner or midside.

- The patch is every mesh node within `radius` of `at`, boundary inclusive.
- When no node is that close (always for `radius = 0`), the patch is the single
  nearest node. Exact ties go to the lowest node index. A patch is never empty.
- Patches of several supports are united, with duplicates removed. Patches of
  several forces are not: each force loads its own, and they add.

A `radius > 0` patch spreads the reaction, which removes the 3-D point-constraint
singularity (stress under a single pinned node grows without bound as the mesh
refines).

### A patch is a hinge

Every patch node gets its **three translations** fixed and nothing else: the
rotations stay free. That is a hinge by construction, and the kind is neither
`FixedSupport` nor `PinnedSupport` (support-realization-policy §2.2 and D2: a
point patch is `Unframed`, and has no Fixed/Pinned split). A tet node carries
no rotational DOF, so restraining a single node's translations cannot restrain
a rotation; only several restrained nodes together do.

## Off-body points

A target is **off the body** when its nearest mesh node is farther away than
the mesh's longest tet edge `h_max`. That makes it an Error, never a silent
snap. The bound is sound without a geometry kernel. A point inside the body lies
in some tet T, so it lies within `diam(T) <= h_max` of one of T's vertices.
Points within one element of the surface therefore snap to it (a documented
tolerance). Points farther out are rejected, and the message names the requested
coordinates, the nearest-node distance, and `h_max`.

## Point forces

**The force is shared by nodal volume** (coordinate-target-fea C3, D9;
`node_patch.rs::patch_weights`). A node's volume is the sum, over the tets
holding it, of the tet's volume over its node count; a patch node carries
`force` times its volume over the patch's total. A single-node patch carries all
of it.

- The weights sum to 1, so the resultant is `force` on every mesh. It acts at
  the weighted centroid of the patch, within `radius + h` of `at`.
- The model is a uniform body force over the part of the ball inside the body,
  not a contact pressure.
- It follows the volume, not the node count: equal shares would pull the
  resultant towards the finer side of a graded mesh.
- A surface traction was rejected (D9): whether a ball patch contains a boundary
  face depends on the mesh, so the load would jump between two rules under
  refinement.

**It is resolved on each mesh that is solved** (I1). A node index dies with its
mesh, so `SolveBoundary` carries the coordinate and
`SolveBoundary::assemble_point_forces` resolves it on the coordinates and tets
the stiffness is assembled from: the synthetic box, the same box with an
as-printed (heterogeneous) material, and the realized body mesh.

**Which solves honour it.** `solve_elastic_static` and `solve_load_cases`, every
overload. `solve_buckling` and `solve_buckling_load_cases` refuse it with
`FeaLoadKindUnsupported`: their reference load is a scalar, and a vector at a
coordinate has none (owned by #7081). The one statement of that matrix is
`stdlib_inputs/loads.rs::honoured_kind`. Modal analysis takes no loads.

**A `PointForce` is a load.** A scene holding only point forces does not raise
`FeaNoLoads` unless they are all zero.

It is not `PointLoad`. That kind's force is spread over the whole x-max face
whatever its `point` names, until #5313 resolves the selector.

## Static solve (`solve_elastic_static`)

- **Face clamp policy** (support-realization-policy D8,
  `ImplicitClamp { unless: PointOnly }`). The legacy root face clamp applies
  **unless the supports list is point-only**: with no `PointSupport`, or with
  any face support beside the points, it applies, and the point patches are
  added on top. Supports add; they never reinterpret.
  - Every scene without a `PointSupport` is unchanged.
  - A point-only model is held by exactly its points (a plate on 3 points).
  - `[FixedSupport(target: face(beam, "root")), PointSupport(..)]` is a
    propped cantilever.
- **Rigid-body guard.** A point-only model whose points leave rigid-body modes
  free would have a singular stiffness. So the solve first counts the
  unrestrained modes (6 minus the rank of the rigid-mode Gram matrix over the
  constrained DOFs) and refuses, naming that count.
  - Two points, or several collinear points, leave the rotation about their line
    free.
  - Three non-collinear points leave nothing free.
  - The guard is skipped when the face clamp applies, because a clamped face
    already pins at least 3 non-collinear nodes.
- **Validation runs on the solve mesh**: the realized mesh, or the synthetic
  box built by the same function and grid as the single-shot solve
  (`synthetic_cantilever_mesh` at `synthetic_grid`), so the node sets
  checked are the node sets solved. Every refusal flows through the solve's one
  pre-solve refusal site.
- **Shell route.** The MITC3 shell path realizes only a root-edge clamp and a
  tip force, so a shell-classified body with a coordinate kind follows the
  shell-failure policy, the message naming the kinds present:
  - `ShellForce.On` is an Error (coordinate targets on the shell path are owned
    by #8262).
  - `Auto` falls back to the tet/solid path with a Warning.
  - `Off` is always tet.
- **Adaptive refinement** is declined for any coordinate kind, with a Warning
  naming those present. The result is the single-shot solve with non-adaptive a-posteriori defaults. Both refinement
  lanes re-derive their boundary conditions by a root-face rule, so their
  estimates would describe another model (θ #8257 lifts this).
- **Radius-0 note** (C9). A Completed solve with any `radius = 0` kind carries
  one `FeaPointSingularity` Info: `max_von_mises` includes a mesh-dependent
  singularity there. The displacement away from the point is not affected. A
  zero-force `PointForce` puts nothing on its node, so it is not noted.
- **UnderConstrained advisory** considers face supports only. A point-only
  list is covered by the rigid-body guard instead.

## Modal solve (`modal_analysis`)

- Point-support DOFs are added to the per-face Dirichlet set before
  normalization.
- A point names no face, so it never becomes a face's "company". It can
  therefore never flip a `PinnedSupport` end face from its lone realization to
  the simply-supported one (the #6663 trap is closed by construction).
- An off-body point fails the modal solve before assembly; a malformed one
  fails at decode.
- There is **no rigid-body guard** (coordinate-target-fea C5). Free and
  partially free modal analysis is legitimate, and it is already reported by
  `W_ModalRigidBodyMode` (or `E_ModalNoModesComputed`).
- A Completed modal solve reports where each point resolved (ζ #8252,
  coordinate-target-fea §11): one `FeaPointTargetResolved` Info per point,
  naming `PointSupport #<i>` (its 0-based position in `boundary_conditions`),
  its `at`, the patch's node count and centroid (both points printed in mm
  to 3 decimals), with the same facts at full SI precision as a
  structured `FeaDetail::PointTargetResolved` payload the GUI lists. The
  patch is resolved over the order-correct node set (P2 midside nodes
  included). A refused or failed solve reports none. The static solve does
  not emit it yet.

## Diagnostic codes

| Code | Severity | Emitted by |
|---|---|---|
| `FeaPointTargetFieldInvalid` | Error | static and modal: an `at`, `radius` or `force` that cannot place or apply the item |
| `FeaLoadKindUnsupported` | Error | buckling: a `PointForce` |
| `FeaPointOffBody` | Error | static and modal: a point off the body |
| `FeaPointSupportsUnderRestrained` | Error | static only: a point-only list leaving rigid-body modes free |
| `FeaPointTargetRequiresTet` | Error | static only: a coordinate kind on a solve forced onto the shell route |
| `FeaPointTargetShellFallback` | Warning | static only: a shell-classified body with a coordinate kind, routed to tets under `Auto` |
| `FeaAdaptiveDeclinedPointTarget` | Warning | static only: `adaptive: true` with a coordinate kind |
| `FeaSyntheticGridCapped` | Warning | static and modal: a point's synthetic grid capped at the DOF ceiling (see Limits) |
| `FeaPointTargetResolved` | Info | modal only: where each point resolved on a Completed solve |
| `FeaPointSingularity` | Info | static only: a Completed solve with a `radius = 0` kind that is not a zero force |

support-realization-policy δ #9383 folds `FeaPointSupportsUnderRestrained`
into `FeaSupportsUnderRestrained`.

## Limits

- **Synthetic boxes resolve `y` only with a coordinate kind, up to a DOF
  ceiling** (coordinate-target-fea C8, ζ #8252;
  `compute_targets/synthetic_grid.rs`). Without one the static
  dims overloads and every modal solve keep the one-element-wide box
  (`ny = 1`). With one, the box gains elements across `y` at the `x` spacing
  (`ny = round(W·nx/L)`), and a thin P2 modal plate (H / min(L, W) < 0.2)
  takes two quadratic layers at an in-plane size of at most 5H/2. A grid above
  `SYNTHETIC_GRID_DOF_CEILING` (40,000 order-correct DOFs) is coarsened
  in-plane to the finest common size that fits, with a
  `FeaSyntheticGridCapped` Warning naming both grids; a point then resolves
  on that coarser grid, and may no longer sit on a node.
- **Load cases with and without a coordinate kind do not combine.**
  `solve_load_cases` meshes each case on its own grid, and the grid depends on
  whether the case holds a coordinate kind. So on the dims overload a case with
  one and a case without have different result grids, and `envelope_*` and
  `linear_combine` over both give undef. Give every case one, e.g. a
  zero-force `PointForce`, when they have to combine.
- **Pinned points off the neutral plane stiffen bending.** Restraining all
  three translations at points away from mid-thickness adds membrane (arching)
  stiffness. Place resting-support points at mid-thickness, or use no more than
  the minimal kinematic set.
- **No per-direction restraint until ε #8256.** Every patch node has all three
  translations fixed, so a kinematic 3-2-1 mount (one point fixed in 3
  directions, one in 2, one in 1) cannot be expressed yet.
- **Modal has no body overload.** Modal point supports address the synthetic
  beam only.
