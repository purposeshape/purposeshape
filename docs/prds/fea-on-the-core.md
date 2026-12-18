# FEA on the core (migration step 5, plan 2)

**Status:** APPROVED by Leo on 2026-12-16 ("Approved", escalation esc-10611-1). Decomposed on 2026-12-17 into tasks #12310 to #12331 (section 14.2 gives each leaf's id; leaf γ₂ is #12315, gate #12316 and #12317; section 14.4 says what the decomposition changed), with the decision task #12333 (warm starts in trials) and the bookmarks #12334 (FEA store), #12335 (FDM) and #12336 (multi-solid bodies); manifest `docs/prds/fea-on-the-core.capability-manifest.md`. He approved the proposed contract wording as "Approve; three come back if changed": plan 1's E1, E3, E5, E6, E7 and E8 and plan 2's FE1 land as written, each by its leaf; plan 1's E2 and E4 and plan 2's FE2 are approved as the starting words, and the leaf that builds each brings him any change before it merges (E2 comes back once task #12077's words are ruled). This is plan 2 of migration step 5 of the new evaluation core (meshing with gmsh, the FEA compute kind, loads). It was produced by the design sitting of task #10611 (escalation esc-10611-1, session team-reify-10611-1188760), from Leo's rulings recorded on that task (`metadata.x_ruling`). The sibling, plan 1, is `docs/prds/geometry-on-the-core.md` (geometry, selectors, the OCCT resource). This text carries the design session's decisions on the findings of two review rounds: the seam decisions with plan 1; ζ pre-checks in place of an edge onto #9381; plan 1 supplies what P23 needs; P10 and P22 stand as stated.

**Contract:** `docs/evaluation-core-contract.md` ("the contract").

**Plan 1** is the geometry plan, `docs/prds/geometry-on-the-core.md`, written in the same sitting. Its leaves are cited by capability, with plan 1's letter of 2026-12-16 in brackets:
- "plan 1's program-owned resources" [α]: resources are added once to a program, with an id, a declared concurrency and #12077's engine version, and cores borrow them;
- "plan 1's description value" [β], with the selector values;
- "plan 1's shared reader hook" [γ]: one `PendingReader` request, "a call answered by a child kind". It declares a child only when every argument is answered and defined. In the same leaf, the kernel-free geometry-member row is split from the kernel slot, so a geometry member answers its description on any host;
- "plan 1's OCCT resource" [δ], which also registers `reify-eval-instances` as OCCT-touching for the one corpus runner;
- "plan 1's realize kind" [ε];
- "plan 1's measure kinds" [ζ₁], which also build `DeclaredTolerance`;
- "plan 1's mesh node" [η]: the tessellate kind's `TessellatedBody`, made on a copy of the shape at the instance's tolerance class;
- "plan 1's selectors and part ordinals" [θ];
- "plan 1's comparison method" [κ₁] and "probe" [κ₂];
- "plan 1's χ", its contract leaf.

**Other documents.**
- The solve plan: `docs/prds/solve-on-the-core.md`.
- The instance plan: `docs/prds/instances-on-the-core.md`.
- The meshing plan: `docs/prds/v0_6/meshing-service.md`. Its contract (C1 to C5, C9) and Leo's rulings in it (D-A, D-J, S2, Q-c) are plan 2's mesh contract. By Q21, plan 2 builds the shared pieces itself (section 13).
- The support plan: `docs/prds/v0_6/support-realization-policy.md`, Leo's rulings R9 and R10.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `b0a9efd592` (2026-12-16) by reading; a reviewer read `00257efef8`. Nothing was built or run. Re-locate at implementation time.

---

## 1. Goal

This plan builds the kinds that mesh a body and run an FEA on the new evaluation core. It is the meshing and FEA half of step 5 of the migration outline (task #10611), and comes after plan 1.

Today, on the new engine, a design that calls `solve_elastic_static`, `solve_buckling`, `solve_load_cases` or `modal_analysis` gets no FEA. Under the new reader the call falls to its function's placeholder body (`reify-expr/src/making.rs::in_function_body`). When this plan closes:

- **Every FEA family runs on the core.** That covers every family the stdlib exposes, in the forms users write (5.8): the box form, which builds its own mesh, and the body form, which reads a volume mesh of a realized body. The shell route is included.
- **An FEA is a child the calling expression declares at its place** (contract Example 7). It runs on a worker resource that turns a panic into a coded failure. Elastic statics start warm from last time's result. Every solve reports progress and honours `cancelled`. Last time's result is returned only when its true relative residual on the new system is within the solve's tolerance.
- **Loads and supports work by selector on a body.** On a body, a load or support named by a selector resolves inside the meshing result to node sets. A target named by a label keeps Leo's rulings R9 and R10. TractionLoad and BodyForce apply (Q14, Q19).
- **gmsh runs only in worker processes** (Q18; D-A), which plan 2 builds (Q21). No new-engine section calls libgmsh in process. A volume mesh records each boundary node's face, edge or vertex as an ordinal of the source shape, never a kernel's number (Q4).

No Reify surface uses the new engine until the session layer switches them all (task #10551). So what can be observed when this plan lands is in the merge gate (P12):
- corpus entries of real `.ri` source, evaluated by the real kinds;
- named scenario tests;
- corpus copies of printer_v01's two FEA definitions;
- an FEA-driven sizing that copies one of them, solved through the solve plan's leaf υ (#11859).

## 2. Background

- **The core is built.** It has resources and sections, held things, `previous`/`keep`, partial results, progress, `cancelled`, the nonce and the debug re-run (`docs/evaluation-core-contract.md`; `crates/reify-eval-core`). The engine version at a section is not built yet (#12077).
- **The instance layer has no compute dispatch** (`adapter/rounds.rs`, module header).
- **The new reader has no route for a compute call.** `reify-expr/src/reader.rs::PendingReader` has `read`, `make`, `open` and `function_not_called`. Plan 1's γ adds one request, "a call answered by a child kind", and plan 2 adds the compute variant on it.
- **`solve_load_cases` is intercepted.** With 5 or 6 arguments the expression evaluator catches it by name (`reify-expr/src/lib.rs`, the `"solve_load_cases"` arm) and evaluates it per case.
- **The old compute hook skips undefined arguments.** It declares nothing for a call with an undefined argument (`reify-expr/src/lib.rs`, `every_arg_defined`).
- **The FEA is kept code.** Each target is a `reify_compute_contract::ComputeFn`: a plain function from values, realization handles, options, warm state and a cancel handle to a `ComputeOutcome` (`dispatch.rs`).
  - The functions are registered in one list (`compute_targets/mod.rs::register_compute_fns`, 18 target strings), plus `shell-extract::extract` (`shell_extract_compute.rs::register_shell_extract_compute_fns`).
  - The solver keeps no process state: parallel work runs in threads scoped to one solve (`solver.rs`, `assembly/global.rs`).
  - The old engine catches a panic at the compute boundary (`engine_compute.rs::call_compute_fn_guarded`, held, read only). That is INV-FEA-2 (`docs/invariants.md`).
- **Two forms of mesh.**
  - The box form meshes in Rust: `elastic_static.rs::synthetic_cantilever_mesh`, and `modal_ops.rs::build_beam_mesh`.
  - The body form reads a gmsh volume mesh that the held engine makes. Its record of which face each node lies on, `VolumeMesh.boundary`, holds OCCT handle ids (`boundary_attachment.rs::NodeAttachment`).
  - The old engine always takes gmsh's tet path (`engine_build.rs`, `dispatch_volume_mesh` called with `force_tet` true; read only). Swept hex meshing is #4746's (held).
- **Targets on a body today are by coordinate.** `elastic_static.rs::resolved_support_targets` skips `Target::Named`. `realized_cantilever_bc_node_sets` clamps x-min and loads x-max. Leo's rulings of the support plan:
  - R10: on the body overload, `Named("root")` or `Named("x_min")` is the bounding box's x-min face set, and any other label is refused (`FeaSupportNotRealized`). The support plan's §6.4 realizes `Named(s)` through `BoxFace::parse(s)`, and only `XMin` is realizable.
  - R9: a PinnedSupport on a realized face is refused.

  Neither refusal is on main yet (#9381, pending).
- **gmsh today runs in-process**, behind one process lock (`init.rs::GMSH_LOCK`).
  - Its options leak: `kernel_real.rs` writes `General.NumThreads`, `Mesh.ElementOrder`, `Mesh.Algorithm3D` and `General.Terminal` and leaves them set, and `mesh_size_scope.rs::MeshSizeScope` restores only the size options.
  - Its version is a constant (`register.rs::GMSH_KERNEL_VERSION`).
  - `reify-solver-elastic` links it and calls it in process from `volume_refine.rs` (adaptive refine) and `mesher.rs` (the swept 2D profile, reached only from the held engine's volume-mesh edge).
- **The meshing plan's α (#8284, done) landed the topology tessellation** (`boundary_topology.rs::TessellatedBody`). Its other leaves are pending, and `crates/reify-meshing` and the worker crate do not exist.
- **Warm state.** Elastic statics warm-start from a CG state (`elastic_static.rs`, `CgWarmState`). `buckling.rs`, `buckling_multi_case.rs` and `multi_case.rs` ignore prior state, and so do the tensegrity targets. `modal_ops.rs`, `dynamics_ops.rs` and `trajectory_ops.rs` keep caches.
- **The two loads.** TractionLoad and BodyForce are refused on every path, naming #5800 (`stdlib_inputs/loads.rs::honoured_kind`). A PressureLoad applies on the synthetic box only. The kernel primitives exist (`neumann.rs::apply_traction_load`, `::apply_body_force`).

## 3. Scope

In scope:

1. **The worker processes, built here (Q21).**
   - The gmsh sequence: the Topological arm, an option scope, and a model clear on every exit.
   - The ordinal record `MeshIdentity`.
   - `SizePolicy`, with the user's `mesh_size` and today's default; the element budget; typed errors.
   - The versioned protocol, the worker binary, the client, the life tie, and the pool as a program-owned resource.
   - One new passing fault (Q20).
2. **The FEA worker resource**, with its panic floor.
3. **Four kinds.**
   - The compute kind: an FEA, or any registered target that reads no realization.
   - The volume mesh, which reads plan 1's mesh node.
   - The shell extraction, for shell-routed solves.
   - The compute variant of plan 1's shared reader hook, and the host's compute slot.
4. **Warm start and return-last** for elastic statics. **The size of the declared tolerance**, as one gated leaf.
5. **Loads and supports.** Label targets keep R9 and R10. Other selectors resolve through ordinals to node sets. TractionLoad and BodyForce apply. PressureLoad applies on a realized mesh. #5313 and #5800 are settled against these leaves.
6. **Adaptive refinement.** In one section for the box form. For the body form, a loop in the body across both resources.
7. **The consumers.** Example 7 in both forms; the two printer_v01 FEA definitions as corpus copies; an FEA-driven sizing through #11859. The Q7 probes. Contract edits FE1 and FE2. The close.

Out of scope:
- Warm starts under trials (Q8). An FEA store that outlives the process (Q9). Mesh morphing (L13; the L-numbers are the decisions of 8.2).
- Shell element families (#4136, L14).
- Implicit and voxel bodies (the later plan).
- Swept hex meshing (#4746, held).
- The meshing plan's old-engine remainders (held, section 13).
- The FDM targets (a bookmark).
- Every surface (#10551).
- Every Part C bullet, Q1 to Q24, and the re-pointings in Part C and Part D (plan 1's χ).
- The declared-tolerance type and its contract sentence (plan 1's ζ₁ and χ).
- Any held file (rule 4).

## 4. Who consumes this

The consumer gate is passed on the basis Leo ruled for the core, instance and solve plans (P12): the corpus is the consumer inside the plan. Two consumers no stand-in can satisfy are added: the corpus copies of printer_v01's `GantryFea` and `AFrame` (leaf λ), and an FEA-driven sizing of the part they model (leaf μ), which is the consumer #8422 named. #8422 itself is cancelled, superseded by #10610 and #10611.

| Mechanism | Consumer in this plan | Later consumer |
|---|---|---|
| Loud refusal of an undispatched compute call | corpus entry (α) | every surface (#10551) |
| The compute variant of the shared hook; the compute slot; the FEA worker | Example 7 box form (β₁); the box families (β₂); λ's copies | `check`/`eval`/GUI (#10551); υ (#11859) |
| Warm start and return-last | the chain-of-edits test (γ₁) | #11889 |
| The size of the declared tolerance | Leo's ruling at γ₂'s gate; γ₂b's build; the duty entry | υ (#11859); #11889 |
| The gmsh sequence and record; the worker; the pool | the volume mesh (ε) | #10551 (ships the worker, owns the pool) |
| Q20's passing fault | W2, W3 | every surface (pending with the error) |
| The volume mesh | the body-form entries (ζ) | #10551 (a mesh shown in the GUI) |
| Targets to node sets | ζ's and η₁'s entries | #5313, #5800 |
| The shell extraction | shell-route entries (σ) | every surface |
| Adaptive refinement | β₂'s and ι's entries | the GUI's adaptive view |
| The probes | θ | every later sharing across trims |
| The other value-only targets | κ | every surface |

## 5. Sketch of approach

### 5.1 Where the code lives, and the crate graph

| Crate | Stratum (`scripts/crate-strata.json`) | What it holds | Depends on |
|---|---|---|---|
| `reify-ir` (existing) | spine | adds `MeshIdentity`, `EntityRef` and `face_closure_nodes` by ordinal (`geometry/mesh_identity.rs`, new), beside `TessellatedBody` | as today |
| `reify-kernel-gmsh` (existing) | kernel | adds `run_mesh_topological`: the C4 sequence, taking and returning `reify-ir` types and its own types (`SizeSpec`, `GmshMeshError`, `MeshDiagnostics`, all in this crate), under an option scope over every option written, and a model clear on every exit. Also the element budget, no `expect` at init, and a test accessor on `init.rs::ensure_initialized`'s `OnceLock` | as today (`kernel-crate-deps`: `reify-build-utils`, `reify-core`, `reify-ir`) |
| `reify-meshing` (new) | spine | `MeshRequest`, `MeshReport`, `MeshError`, `SizePolicy`, `MESH_PIPELINE_VERSION`; the protocol (frames, `PROTOCOL_VERSION`, handshake, wire forms of the Topological request and of `MeshIdentity`); the client `WorkerMeshService` (spawn, life pipe, deadline, crash boundary) | `reify-ir`, `reify-core`; external `serde`, `bincode` |
| `reify-mesh-worker` (new binary) | frontend | the worker: reads requests, calls `run_mesh_topological` and converts its `GmshMeshError` to `MeshError`, writes replies; the life-pipe watcher; a `fault-injection` feature whose fault is carried in the request | `reify-kernel-gmsh`, `reify-meshing`; never `reify-kernel-occt` |
| `reify-eval-compute` (new) | engine | the FEA worker and gmsh-pool resource types; the compute, volume-mesh and shell-extraction kinds; the compute table | `reify-eval-core`, `reify-eval-instances`, `reify-meshing`, `reify-compute-contract`, `reify-eval` (P1). **Never `reify-kernel-gmsh`, and no OCCT crate** (P23). Dev-dependency on `reify-kernel-gmsh` only, for W5's probe |

- **gmsh is linked into the new engine only transitively, and never called from it.** It is reached through `reify-eval` and `reify-solver-elastic`, which keep `reify-kernel-gmsh` until the old engine goes (switch list, 5.9). No new-engine section calls libgmsh in process. Every in-process gmsh call reachable from a new-engine FEA section is either moved behind the pool (ι, the body-form adaptive refine) or not reachable.
  - The swept 2D profile mesh is reached only from the held engine's volume-mesh edge.
  - The box-form adaptive lane meshes in Rust.
- **The adapter's part, in `reify-eval-instances`.** `adapter/unbuilt.rs`, `adapter/reader.rs`, `adapter/rounds.rs`, `adapter/drive.rs`, `core_seam.rs`, and the member-kind table's compute slot (`member_kinds.rs`).
- **The evaluator's part, in `reify-expr`.** `reader.rs` (the compute variant on plan 1's request); `lib.rs` and `dual_eval.rs` (the `solve_load_cases` intercept bypassed under the new reader, in both places).
- **One corpus runner, in the instance crate** (P24), as the solve plan has it (#11835).
  - `reify-eval-instances` gains dev-dependencies on plan 1's `reify-eval-geometry` and on `reify-eval-compute`. The runner's host (`tests/corpus_runner/solving.rs::solving_host_and_kinds`) fills the geometry kernel slot and the compute slot.
  - There is no second runner target. If the feature-union crate objects, the fallback and escalation route are the solve plan's.
  - The worker reaches the runner through `REIFY_MESH_WORKER`, set by the gate prebuild or the generated nextest environment (δ₂).
- **Each new crate adds its row to `crates/workspace-feature-union/Cargo.toml`**, beside its row in `scripts/crate-strata.json`.

### 5.2 The two resources

| | FEA worker | gmsh pool |
|---|---|---|
| What it is | a thread pool running a compute function in process | worker processes (`reify-mesh-worker`) spoken to by `reify_meshing::WorkerMeshService` (Q18, D-A) |
| Owned by | the program (Q2) | the program (Q2) |
| Concurrency | up to N = available parallelism, a host setting (P2) | up to N workers = available parallelism, a host setting; one spawned when the resource is added, the rest lazily (P15) |
| A section is | one compute call on one pool thread, inside a wrapper that catches an unwind (INV-FEA-2) | one request to one worker; it blocks on that worker's reply (O4) |
| Engine version (R-A) | a constant, as #12077 requires of a resource with no outside engine: the solver is the kind's own code under O12 (P4) | the `gmsh_version` in the first worker's handshake, read when the resource is added (plan 1's rule) |
| What a section may leave (O16) | nothing: the progress context is installed for the section and restored (`solver_progress.rs::SolveDispatchContextGuard`) | nothing in the worker. The worker process is the resource's state, so every option a request writes is restored and the model cleared on every exit, failures included; a request answers alike on any worker at any point of its life |
| What it keeps (O11) | nothing | nothing: the reply carries the mesh; no worker session is used (P16) |
| Panics (O17) | caught by the section's wrapper and returned as a coded failed outcome, stored: the solver is pure Rust with no process state, so a panic follows from the inputs | a panic or crash is a dead child process, which the client sees |
| Cannot start | n/a | the first worker is spawned when the resource is added, so a pool that cannot start is a dead resource, which the core already reports (Q20) |
| Effects outside the process (contract 5.5) | none | the workers. Each is tied to reify's life by a life pipe (below) |
| O11 test | `fea_worker_is_dropped_before_its_program_drop_returns` | `gmsh_pool_workers_end_before_its_program_drop_returns` |

**The life pipe.**
- Reify holds the write end, opened close-on-exec, so no sibling worker inherits it. Each worker inherits only its own read end.
- A thread in the worker blocks reading it and calls `_exit` at end of file.
- The kernel closes the write end when reify exits by any route, `process::exit` included. So a worker busy in a long generate still ends.
- The test is W1.

### 5.3 The compute call

- **The call reaches the reader as a compute request.** When the evaluator, under the new reader, reaches a call to a function with an optimized target (`CompiledFunction.optimized_target`), it asks the reader through plan 1's shared hook, "a call answered by a child kind", with the compute variant. It never evaluates the placeholder body. The `solve_load_cases` intercept is skipped under the new reader, so that call is a compute call too.
- **The adapter declares the child.** The child sits at the call's place, named by the call's chain as makes are. Its declaration is the compute kind with the target, each argument value as a constant, and the options. The cell waits, then evaluates on with the child's value (contract Example 7). The child's diagnostics join the unit's result (O14). A failure of the child blocks the unit, by the ref.
- **A child is declared only when every argument is answered and defined.** That is a rule of the shared request (plan 1's γ). An answered but undefined argument leaves the call undefined with that argument's class, as the old hook's `every_arg_defined` gate has it.
- **The host registers a compute slot.** It is shaped like plan 1's geometry slot and names the targets the host carries. A target it does not carry, or an empty slot, refuses at need time with `no-kind-supplied`, naming the target and its owner (a leaf of this plan, or the FDM bookmark).
- **A compute call at a site the walk does not number** answers `Unbuilt::UnnumberedCompute`, as `UnnumberedMake` does.
- **A call inside a constraint's own expression** is declared by whichever node evaluates that expression: the verdict, and the solve plan's measure node. Both declare the same child with the same inputs, so the store holds one FEA. This answers item 3 of the note the solve plan's session wrote onto task #10611 on 2026-12-13 (which node a search reads for an FEA call written inside a constraint's own expression), for υ.

**What an FEA result is** (instance plan rule B; #10611 E.4).
- **The result is a made value.** An FEA result is a structure value of its stdlib type (`ElasticResult`, `BucklingResult`, `ModalResult`, `MultiCaseResult`), made by built-in code where it is returned. Its definition's constraints are checked on it as on any made value.
- **Every field the kind writes is declared, or lives in the compute node's `detail`.** Dispositions:
  - `ModalResult.topology` is written as `Undef` by the kept builder and is undeclared, owned by #7097. The core's kind leaves it out of the value: nothing is lost, and #7097 keeps owning the declaration.
  - `CarriedTopology` has no production writer (`result_topology.rs` has only a reader, `carried_topology_from_result`, and tests). Nothing to dispose.
  - The shell extraction's `ShellExtractionResult` is the shell-extraction kind's own result (5.4), never a `.ri` value.
- **`iterations` and `warm_started` are left undefined** (L1), as degraded fields with a recorded reason (INV-PD-2). The first leaf that makes FEA results (β₁) removes `constraint iterations >= 0` from `ElasticResult` (`solver_elastic.ri`) and `BucklingResult` (`solver_buckling.ri`); otherwise every result would carry an undetermined verdict. It updates the tests that count those constraints (`harness_geometry_solver/solver_elastic_tests.rs`, `harness_mechanics/buckling_stdlib_compile.rs`). No tracked `.ri` reads `iterations`.

### 5.4 The kinds

| | Compute (FEA or other) | Volume mesh | Shell extraction |
|---|---|---|---|
| **Declared by** | the calling expression (5.3) | the compute node, for a body argument (ζ) | a shell-routed solve, as its child (σ) |
| **Reads** | target, argument values, options; for a body, its volume-mesh child and plan 1's selector resolutions (declared by `KindId`, read as `reify-ir` types; P23) | plan 1's mesh node for the body (a `TessellatedBody` made on a copy at the tolerance class); the call's `element_order` and `mesh_size` | the options and the slab SDF the solve hands it (`shell_solve.rs::build_slab_sdf`, from the solve's `height` alone) |
| **Key** | recipe (id, version; #12077's step at a section) + contents read | the same, with `MESH_PIPELINE_VERSION` in the kind's version | the same |
| **Result** | `Computed { value, tolerance: Option<plan 1's DeclaredTolerance>, diagnostics, detail }` | `MeshedBody { volume: VolumeMesh (boundary: None), identity: MeshIdentity }` | `ShellExtractionResult`: the mid-surface and that surface's own naming records |
| **Content** | not hashed by value | not hashed by value | not hashed by value |
| **Size** | field data and kept warm state | nodes, elements, identity | mid-surface and records |
| **Determinism** | none by default; a cold `deterministic: true` run claims deterministic for the kind's VERSION once θ's probe passes; never after `previous` | none until θ's probe passes for that gmsh version | none until probed (θ) |
| **Section** | one on the FEA worker; the body-form adaptive loop alternates with the pool (ι) | one request on the pool | one on the FEA worker: `reify-shell-extract` is pure Rust and reads no B-rep |

- **The shell extraction carries the old engine's behaviour exactly** (P19). Read from `engine_eval.rs::insert_shell_extract_upstream` (held, read only):
  - **Its value is unread, on both engines.** Its input is a placeholder grid made from `height` alone, and the FEA trampoline classifies the route and solves the shell on its own. The extraction's value only enters the FEA node's key.
  - **Its only effects are its diagnostics and one failure.** Under `ShellForce.On`, a failed extraction's Error diagnostics fail the solve. Under `Auto` or `Off`, a failed extraction adds one Warning, and the shell solve proceeds as today.
  - **No `elastic_static.rs` edit.**
  - **The Warning is the one `crates/reify-cli/src/main.rs` calls misleading** (it says "falling back to tet meshing" while the shell solve runs). #4244, done, removed its cause on the CLI, and no live task owns its text. So it goes on 5.9's list for #10551.
- **`force_tet` and `require_hex_wedge`** are read by the compute kind's options decoder and declared ignored with owner #4746, as today (`stdlib_inputs/elastic_options.rs`). A mesh request carries no element type, and every core mesh is tet.
- **One enumeration.** Plan 1's part enumeration is the `TopExp::MapShapes` order of the topology tessellation. The mesh node, `MeshIdentity` and plan 1's selector resolution name parts alike.
- **Every kind gets the two-places test** of contract 5.4.

### 5.5 Loads and supports

- **Labels on a body keep Leo's R9 and R10**, in kept code, by coordinate on the mesh.
  - `root` or `x_min` on a support clamps the x-min face set of the bounding box.
  - Any other label is refused with `FeaSupportNotRealized` (in kept code, by #9381; on the new engine, until then, "not built yet" naming #9381).
  - A PinnedSupport on a realized face is refused (R9).
  - A tip PointLoad keeps today's spread over the x-max face (`cantilever_tip_load`).

  In kept code the two refusals are #9381's, in the shared trampoline; #9381 is their one owner. #9381 is transitively held (through #9379 → #9121), so ζ does not wait on it. Instead, on the new engine, before the kept trampoline is called, the compute kind answers "not built yet" naming #9381 for the two shapes R9 and R10 refuse: a label on a body other than `root` or `x_min`, and a PinnedSupport on a realized face (P21). No kept code changes, and the old engine's answers do not change. `root`/`x_min` and the tip load run through the kept code as today. No fixture is rewritten.
- **A non-label selector on a body is new (#5313).** This covers predicates, roles, provenance and coordinates. Plan 1's selectors and part ordinals resolve it against the body's shape, and the compute node's key holds both that resolution and the mesh, so the ordinals agree (Q4).
  - A face gives `MeshIdentity::face_closure_nodes` (interior, rim and corners).
  - An edge gives its nodes and its end vertices.
  - A vertex gives its node.
  - A body selector on a single-solid body gives the solid. A multi-solid body answers "not built yet", naming the bookmark "multi-solid bodies in FEA on the core", filed in section 13 (`MeshIdentity` gains an element-to-solid map when one is needed).
  - A face traction gives the face's boundary triangles.

  A selector that matches nothing keeps `SelectorNoMatch`, naming the selector.
- **A PointLoad on a vertex selector** is applied at that vertex's node. It is new. A point load on one node is a stress singularity, so no accuracy bound is asserted on it (12).
- **The box form realizes no shape** (P7). Its labels resolve against the synthetic mesh by the six box-plane names and `root`/`tip`, as today (`elastic_static.rs::BOX_FACES`, `::box_face_plane`).
  - A face it lacks keeps today's coded warning, `FeaPressureFaceUnresolved` for a pressure, with a sibling code for a traction, and the load is not applied. For example, `face(body, "top")` in `dcr_load_ctor_dimension_silent.ri`: `top` is not a box-plane name.
  - A BodyForce target on the box form means the whole box, so `solid_body(body, "all")` there gives the box's every element.
- **The kept decoders.**
  - The box-form leaf converts plan 1's label selector value to `Target::Named` (`stdlib_inputs/target.rs`, `supports.rs`, `loads.rs`, and `modal_ops.rs`'s `build_dirichlet_bcs` and `displacement_at`'s FaceSelector overload).
  - The body-form leaf adds a `Target` variant holding resolved node sets.
- **Coordinate targets** re-resolve on every mesh, as today.

### 5.6 Warm start and return-last

- **Warm start only where the kept code takes prior state.**
  - Elastic statics (`CgWarmState`): the body asks `previous`, passes the kept state, and keeps the new one (`keep(state, bytes)`).
  - Buckling, multi-case and the tensegrity targets ignore prior state, and run cold.
  - Modal, dynamics and trajectory keep caches, not warm starts. On the core they run cold: equal inputs are found in the store by key, and using `previous` would make the result non-deterministic by contract.
  - A run under a view is handed nothing (Q8). A run with `deterministic: true` does not ask `previous`.
- **Return-last.** Last time's result is returned (the same `Arc`) only when two things hold:
  - its solution's **true relative residual** on this run's system, ‖f − K·u‖/‖f‖ over this run's assembled K and f, is at or below the solve's `cg_tolerance`, on the same mesh and DOFs;
  - this run's diagnostics equal its own.

  The CG stop test is not that check: CG checks its recurrence residual (`solver.rs`). The true residual is computed today only by `linear_solve/system.rs::SpdSystem::relative_residual`, which is `pub(crate)`. γ₁ makes it public and calls it.

  So return-last costs this run's assembly of K and f plus one product. It saves the solve and the readers' re-runs, not the assembly. Matching iteration counts is not required (L2).
- **The test** (10572 ruling). A chain of edits run warm; at each step the answer passes the same true-residual check against a cold solve of the same inputs.
- **#11889.** #11889's judgement is a yes/no function of two results, and needs the kind's tolerance. So until γ₂b supplies one, the FEA kind is counted, not judged, by #11889's check.
- **The declared tolerance.** Its type is plan 1's (`DeclaredTolerance`, built by plan 1's ζ₁, structured, one bound per declared field). Its size is one PRD leaf, γ₂, filed as three tasks:
  - γ₂a measures warm against cold on the corpus's FEA entries and commits the note;
  - a deterministic decision gate (`always_escalates`) carries the note to Leo;
  - γ₂b builds what he rules: the declared tolerance on FEA results, and the FEA kind's judgement for #11889.

  Until γ₂b lands, a warm FEA result declares no tolerance, and a solve does not read it as exact. A cold `deterministic: true` result needs none once probed (θ).
- **Carrying a tolerance through a reading expression** (`max(von_mises(result.stress))`) is υ's (#11859).

### 5.7 Progress, cancelling, partials, failures

- **Progress.** Each iteration's `(solver kind, iteration, residual)` goes out through the section. A last note gives the iteration count and the warm flag (L1).
- **Cancelling.** The solver polls `cancelled`. A cancelled mesh request ends its worker. Nothing is stored.
- **Partials.** Only the adaptive loops emit them. ι, the first real kind that does, measures the display refresh contract Part C leaves until then.
- **Stored outcomes** (they follow from the inputs):
  - an FEA failure (`Failure::Described` with the FEA detail);
  - a solver panic caught by the FEA worker's wrapper;
  - a solver limit;
  - what a mesh request's reply explains, which is gmsh's own error return (`MeshError::Geometry`, `TopologyInvalid`, `EmptyResult`) and `BudgetExceeded`, the "too big" outcome (Q20).
- **The one new passing fault (Q20).** A worker that died without its request explaining it, or that ran past the host's deadline, is returned in place of a result and never stored. The path shows pending with the error, and asking again retries on a fresh worker. It is a new `OutsideFailure` variant (`crates/reify-eval-core/src/failure.rs`), added by δ₃, which proposes contract edit FE2. Q11's "None now" stands for everything else.
  - **A consequence of Q20:** a crash that does follow from the inputs (gmsh dying on one body every time) runs again on every ask, since it is never stored.
  - **Fault injection is carried in the request**, not in an environment variable a respawned worker would inherit, so the retry after an injected fault meets a healthy worker.
- **A pool that cannot start** is a dead resource (5.2).

### 5.8 The families carried

Measured at `b0a9efd592`. The `solve_*` calls were counted with `git grep -n -E '\bsolve_[a-z_]+\s*\(' -- '*.ri'`, without `fn solve_` definitions or lines starting with `//`. The other functions were counted the same way outside `crates/reify-compiler/stdlib`.

| Target | Forms | Calls / files | Leaf |
|---|---|---|---|
| `solver::elastic_static` (3 overloads) | box (law; material field); body | 55 calls | box: β₁; body: ζ |
| `solver::multi_case` (2 overloads) | box; body | 4 | box: β₂; body: ζ |
| `solver::buckling`, `solver::buckling_multi_case` | box | 4; 1 | β₂ |
| `modal::free_vibration`; `modal::mechanism_modal`, `modal::transient_response`, `modal::displacement_at` | box (beam mesh); no mesh | 20 / 14; 4 / 4, 2 / 2, 2 / 2 | β₂ |
| `shell-extract::extract` | inserted upstream of a shell-routed solve; the design session counted 14 tracked `.ri` that use the shell route | (no direct calls) | σ |
| tensegrity, `dynamics::inverse_dynamics`, `trajectory::*` | no mesh | 13; 9; 12 | κ |
| `fdm::*` | read a realization; temp files | 1 | bookmark |

- **Adaptive.** On the box form (4 of the 7 adaptive files: `l_shaped_error_indicator.ri`, `dwr_cantilever_energy.ri`, `dwr_cantilever_qoi.ri`, `unfenced_signatures_smoke.ri`) it runs in one FEA section, in β₂. On the body form (`fea_body_cantilever_adaptive.ri`, `fea_body_cantilever_adaptive_refined_vs_seed.ri`) it is ι's. Until ι lands, ζ answers "not built yet" naming ι **before the kept trampoline is called**: given a realized mesh, the trampoline would run its gmsh-realized lane in process. The seventh, `implicit_solids_fea_body.ri`, uses `implicit(...)` and goes to the implicit-body decision task.

### 5.9 What changes at the switch

Some changes land before the switch, each in its own leaf: β₁ removes two stdlib constraints; ζ and η₁ change kept code; η₁ updates three fixtures. The list below is what the switch changes. ν writes it onto #10551:

- **Stdlib fields.** `ElasticResult.iterations`, `ElasticResult.warm_started` and `BucklingResult.iterations` leave the stdlib. `examples/fea_shell_channels.ri` drops `iterations: 0`.
- **Handle-keyed mesh types.** `VolumeMesh.boundary`, `BoundaryAssociation` and `NodeAttachment` go.
- **gmsh in process.** `reify-solver-elastic` drops `reify-kernel-gmsh`, and with it every in-process gmsh call (the old engine's adaptive lane and swept 2D profile).
- **One OCCT per process.** The one-OCCT-per-process guard (#7440's) is restated per binary.
- **Body solves.** On the core they honour `mesh_size` (Q-c), which the old engine does not. ζ lists the fixtures whose numbers move.
- **The compute functions** in `reify-eval` stay unless #9004 has moved them (told to Leo; it stands).
- **The production host** ships `reify-mesh-worker` beside `reify` and `reify-gui`, builds it in `scripts/run-gui*.sh`, and owns both pools.
- **The disk cache goes with the old engine:** the `reify cache` command (`crates/reify-cli/src/cache.rs`) and `REIFY_CACHE_DIR` (Q9).
- **Labels** change nothing at the switch: once #9381 lands, R9 and R10 hold on both engines, and plan 2's pre-check is gone.
- **The shell-extraction Warning's text** says "falling back to tet meshing" while the shell solve runs (`crates/reify-cli/src/main.rs` calls it misleading). It is to be reworded, since no live task owns it.

## 6. Contract (the H half)

```rust
// reify-ir
pub enum EntityRef { Face(u32), Edge(u32), Vertex(u32) }      // ordinals of the source shape
pub struct MeshIdentity { pub node_entity: BTreeMap<u32, EntityRef>, pub face_triangles: Vec<Vec<[u32; 3]>> }
impl MeshIdentity {
    pub fn face_closure_nodes(&self, faces: &BTreeSet<u32>, topology: &BoundaryTopology) -> Vec<u32>;
    pub fn validate(&self, topology: &BoundaryTopology) -> Result<(), TopologyInvariant>;
}

// reify-kernel-gmsh (inside the worker only)
pub fn run_mesh_topological(body: &TessellatedBody, size: SizeSpec, order: ElementOrderTag, budget: u64)
    -> Result<(VolumeMesh, MeshIdentity, MeshDiagnostics), GmshMeshError>;

// reify-meshing
pub const PROTOCOL_VERSION: u32;  pub const MESH_PIPELINE_VERSION: u32;
pub enum SizePolicy { User { h: f64 }, Default }               // Default = today's auto size
pub enum MeshError { Geometry{..}, TopologyInvalid(..), EmptyResult{..}, BudgetExceeded{..},
                     WorkerLost{ why: WorkerLoss } }            // WorkerLost: Q20's passing fault, never stored
pub struct WorkerMeshService { /* spawn, life pipe, deadline, respawn */ }

// reify-eval-compute
pub struct FeaWorker;                                           // concurrent up to N; catches unwinds
pub struct GmshPool { client: WorkerMeshService, version: String }
pub struct Computed { pub value: Value, pub tolerance: Option<DeclaredTolerance>,
                      pub diagnostics: Vec<Diagnostic>, pub detail: Vec<StructuredComputeDetail> }
pub struct MeshedBody { pub volume: VolumeMesh, pub identity: MeshIdentity }
```

**Invariants**, each checked where the value is made and where it is read:

1. A `MeshIdentity` holds ordinals only. Every boundary node has one entry, and every face ordinal owns a triangle (C5).
2. Every request leaves its worker's options and model as found, on every exit. A request answers alike on any worker.
3. Neither resource keeps a result or a held thing. No worker outlives reify, by any exit route.
4. No compute call evaluates a placeholder body. An undefined argument declares no child.
5. Every engine call is inside a section on its resource. **No new-engine section calls libgmsh in process, and `reify-eval-compute` names no `reify-kernel-gmsh` dependency.**
6. A returned-again result's true relative residual on this run's K and f is at or below `cg_tolerance`, and its diagnostics equal this run's.
7. A result shows nothing of how it was reached. Every field written is declared, or lives in `detail`.
8. A panic in an FEA section is a stored coded failure. An unexplained worker death or a deadline is Q20's passing fault and is never stored.
9. A target the slot does not carry answers `no-kind-supplied`, naming its owner.

## 7. Proposed contract edits

Plan 1's χ lands every Part C bullet (Q1 to Q24), the re-pointing of "Warm starts under a view" and Part D's "A store that outlives the process", and the declared-tolerance sentence (plan 1's ζ₁/χ). This plan's edits are named FE so they do not collide with plan 1's.

| # | Section | Text now | Proposed text | Amendment-log row | Leaf |
|---|---|---|---|---|---|
| FE1 | Example 7, last paragraph | "The other form of the call takes a body. There the compute node also reads the body's volume mesh, itself a node, and its loads name faces relative to the body's description. Not run here." | "The other form of the call takes a body. There the compute node also reads the body's volume mesh, itself a node. The mesh records, for each boundary node, the ordinal of the face, edge or vertex of the body's shape it lies on, never a number a kernel handed out (5.4). Each load and support named by a selector is resolved against the same shape to ordinals and from them to node sets; one named by a label keeps the rules of `docs/prds/v0_6/support-realization-policy.md`. `docs/prds/fea-on-the-core.md` builds it." PROPOSED | 2026-12-16 · Example 7 · replaced · Q4, Q14 · ζ's entry | ν, after Leo approves |
| FE2 | 9, "A failure that does not follow from the inputs is not an outcome: cancelled, out of memory, a request's budget exhausted." | as now | "...: cancelled, out of memory, a request's budget exhausted, or an outside worker that died without its request explaining it or ran past the host's deadline (Leo, 2026-12-16, Q20). Asking again tries a fresh worker." PROPOSED | 2026-12-16 · 9 · widened the list · Q20 · W2, W3 | δ₃, escalated before merge |

## 8. Decisions

### 8.1 Leo's rulings (from #10611 `metadata.x_ruling`)

- **Q1** "Two plans, one design (Recommended)".
- **Q2** "The program owns it. Do not assume that all kernels will need to be single threaded nor accessed exclusively (AIUI OCCT does, but we may later have a geometry kernel that is natively multithreaded and/or reentrant and I don't want our design to be unable to take advantage of that)". Applied in 5.2, P2 and P15.
- **Q4** "Two layers (Recommended)". **Q6** "Setting flows down; purpose checks (Recommended)". **Q7** "Not until probed (Recommended)". **Q8** "Cold for now, with a trigger (Recommended)". **Q9** "Later, on a trigger (Recommended)".
- **Q11** "None now (Recommended)", except Q20.
- **Q14** "Into plan 2 (Recommended)". **Q15** "Neither changes here (Recommended)".
- **Q16, Q17, Q22, Q23** are plan 1's.
- **Q24**, plan 1's: "Release the move (Recommended)". Plan 1's make-a-shape leaf is released by name to move the naming driver out of the held `engine_build.rs` into kept code. Plan 1's χ lands the Part C bullets for Q1 to Q24.
- **Q18** "Keep D-A: worker now (Recommended)". gmsh runs in a worker subprocess, a separate binary that links libgmsh and not reify-kernel-occt, with a versioned request/response protocol, a timeout and a crash boundary. D-J, S2, Q-c and C1 to C5 are plan 2's mesh contract, by a seam, not a supersession.
- **Q19** "At the language level, direction and scalar. Internally, any represent that works well is acceptable to me (it's an implementation detail)".
- **Q20** "One new passing fault (Recommended)". As put to him:
  - A worker that died without the request explaining it, or that ran past the host's deadline, is returned in place of a result and never stored. The path shows as pending with the error, and asking again retries on a fresh worker.
  - A mesh that is simply too big is a stored result, through the element budget, which does follow from the inputs.
  - A pool whose worker cannot start is a dead resource, which the core already reports.
  - Q11's "None now" stands for everything else.
- **Q21** "Plan 2 builds them itself (Recommended)". As put to him:
  - The facade, the ordinal mesh record and the worker (binary, protocol, client, pool) become plan-2 leaves, built to the meshing plan's contract as he ruled it (C1 to C5, C9, D-A, D-J), with their signals on the new engine.
  - The meshing plan's tasks #8285, #8287, #8289 and #8292 are narrowed to what remains for the old engine and held behind #10510, with #8286, #8288, #8290, #8294 and #8295.
  - #8291 (sizing policy) and #8293 (worker sessions) stay as they are.
  - This replaces Q18's wording, "depend on that plan's kept-code leaves". Q18's pick, the worker now, stands.
- **The support plan's rulings, carried:** R9 "Refuse (Error)" and R10 "Refuse, FeaSupportNotRealized (Recommended)". R10 lets `root` or `x_min` through (the support plan's §6.4, `BoxFace::parse`, `XMin` only) and refuses every other label.
- **Told to Leo, standing** (the design session's decisions):
  - Targets on a real body keep R9 and R10.
  - printer.ri is replaced by copies of its two FEA definitions.
  - The FEA keeps its panic floor (INV-FEA-2).
  - Last time's result is returned only if it passes the solver's own convergence test on the new system, and the size of the declared tolerance is one gated leaf that brings him its measurement.
  - `TractionLoad.direction` is required, with no default: a traction with no direction is a pressure, which `PressureLoad` already is. This is the design session's reading of Q19, told to Leo.
  - Shell-routed solves get a leaf.
  - The compute functions stay in `reify-eval` until #9004 (P1).
  - Body-form adaptive answers "not built yet" until ι.
- **Earlier rulings:** R-A, R-B and R-C; the 10572 rulings; one cheap look.

### 8.2 The design session's decisions (each this plan's choice; say if wrong)

- **L1:** the result loses `iterations` and `warm_started`, which become notes.
- **L2:** return-last, with the true-residual check on this run's system in place of the old iteration-count match.
- **L3:** every engine call runs in a section or a child.
- **L4 (gmsh):** options are restored and the model cleared, inside the worker.
- **L6:** `expect` at init becomes an error.
- **L7:** the gmsh version comes from the handshake.
- **L8:** the workers are tied to reify's life.
- **L13:** no morphing. **L14:** shell element families are untouched.
- **Seams:**
  - one shared reader hook, plan 1's γ;
  - one enumeration;
  - one declared-tolerance type and its contract sentence, plan 1's;
  - one tessellation: plan 1's mesh node is what the volume mesh reads, and plan 2 has no meshable-body kind;
  - label selectors are plan 1's values, and labels on a body keep R9 and R10;
  - registration comes from #11835 and plan 1's α;
  - concurrency is declared per resource;
  - one corpus runner, in the instance crate, with dev-dependencies on both new crates, and plan 1's kernel-free geometry-member row;
  - ζ pre-checks R9's and R10's shapes on the new engine, naming #9381, in place of an edge onto it;
  - γ₂ is filed as three tasks.
- **β is split** into β₁ and β₂.
- **#8422** is cancelled, so μ names "the consumer #8422 named".

### 8.3 This plan's own choices; say if wrong

- **P1. Call the compute functions where they live**, through one shared table in `compute_targets/mod.rs`.
- **P2. FEA worker N = available parallelism.**
  - *Why it is safe:* the solver has no process state, and its threads are scoped to one solve.
  - *Why it helps:* a short solve need not wait behind a long one.
  - *Cost:* overlapping parallel solves oversubscribe cores, which is section 16's measurement.
- **P4. The FEA worker names no outside engine.** A determinism claim is keyed to the kind's VERSION (O12). The Q9 bookmark notes that a disk store must rest on more than a hand-raised version.
- **P5. One compute kind, generic over the table**, with a version per family.
- **P6. `MeshIdentity` sits beside `VolumeMesh`**, in `reify-ir`, so the kernel crate can produce it under `kernel-crate-deps`.
- **P7. The box form keeps its named planes**, and a BodyForce target there means the whole box.
- **P8. Partials come only from the adaptive loops.**
- **P9. TractionLoad and BodyForce each gain `direction : Direction`**, with a scalar magnitude, as Q19 rules.
  - `BodyForce.direction` mirrors `Gravity`'s declaration (`fea_multi_case.ri`: `param direction : Direction = dir(0.0, 0.0, -1.0)`).
  - `TractionLoad.direction` is required, with no default (the design session's reading of Q19, 8.1).
  - Internally each is the vector the kernel primitives take.
  - **The tracked sources η₁ must update.** Outside the stdlib, three tracked `.ri` construct both loads: `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri`, `migration_v0_3_load_magnitudes_after.ri` and `migration_v0_3_load_magnitudes_before.ri`. `dcr_load_retype_target_resolves.ri` uses structures of its own. η₁ adds `direction` to each of the three TractionLoad constructions, so their pinned dispositions stand. The pins are `harness_ctor_conformance_survey/disposition.rs`, `fea_load_retype.rs`, `harness_cli/corpus_no_bare_scalar.rs` and `tests/prd-gate/struct-ctor-conformance-probe-set.json`.
- **P10. Buckling: λ is the factor on the whole applied load set**, as `solver_buckling.ri` already states (DD-1 above `critical_load`). A stated decision, told to Leo.
- **P11. The box path honours the two loads on both engines; the realized path only on the core.**
- **P12. The consumer gate**, as the earlier plans passed it.
- **P13. Documentation** gets the instance and solve plans' exception, with the obligation on #10551. Stated here, told to Leo.
- **P14. α refuses loudly first.**
- **P15. gmsh pool N = available parallelism.**
  - *Why:* each request is one thread (D-J), and workers share nothing.
  - *How:* one worker spawned when the resource is added, for the version and "cannot start"; the rest spawned lazily.
  - *Cost:* memory per worker, which #10551 sets for the shipped program.
- **P16. Adaptive remeshing uses self-contained requests.**
  - Each refine sends the seed's topology tessellation and the new size field. Kept code gains request-taking variants beside the in-process ones, and the old engine's lane is unchanged (`solve_elastic_static_body_e2e.rs::body_adaptive_solve_runs_the_gmsh_realized_localized_lane` stays green).
  - A pinned worker session would be a held thing (O10), and stays #8293's.
  - A mesh failure mid-loop fails the solve with the described error. #8248's partial-result handling, if it lands, is adopted by whichever lands second.
- **P17. The crate layout of 5.1.**
  - `reify-meshing` is spine: it depends only on `reify-ir`, `reify-core` and external crates.
  - The worker binary is frontend: a shipped binary, as `reify-cli` is.
  - `run_mesh_topological` stays in the kernel crate on `reify-ir` types, so `kernel-crate-deps` holds.
  - `MeshError` and the wire forms live in `reify-meshing`. The worker converts the kernel crate's error.
- **P18. The element budget is built here (δ₁)**, so Q20's stored "too big" outcome exists.
  - The budget is a host setting. Over budget, the request answers `MeshError::BudgetExceeded` at once, with no regeneration.
  - δ₁ mints the one code `MeshBudgetExceeded`, the meshing plan's C12 name. #8291's check for that code is removed at decompose (13), so δ₁ does not satisfy it early.
  - #8291 keeps the default sizing policy D-D, the raising of h with its `MeshSizeBudgetBound` warning, `SizingTerm` and `Engine::with_size_policy`. δ₁ makes none of them.
  - The default size stays today's (`auto_size::auto_mesh_size_from_features`).
- **P19. The shell route** (5.4).
  - The shell extraction runs on the FEA worker: it reads the slab SDF, not the B-rep.
  - Its naming records stay in its own result (`shell_extract_compute.rs::fold_mid_surface_attributes_into_table` is not called).
  - It carries the old behaviour exactly: its value is unread; under `On` its failure fails the solve; under `Auto`/`Off` it adds one Warning and the shell solve proceeds; no `elastic_static.rs` edit.
  - The body form forces the tet route, so the extraction is a box-form child only. No held edit is needed: the old engine's insertion is replaced by the compute kind's own declaration.
- **P20. The decoders.** On the box form a label selector becomes `Target::Named`. On the body form, non-label selectors become a new node-set `Target` variant (5.5).
- **P21. The seam with the support plan.** ζ does not depend on #9381, which is transitively held.
  - On the new engine, before the kept trampoline is called, the compute kind answers "not built yet" naming #9381 for the two shapes R9 and R10 refuse: a label on a body other than `root` or `x_min`, and a PinnedSupport on a realized face.
  - The pre-check lives in `crates/reify-eval-compute/src/body_target_precheck.rs` (new). No kept code changes, so the old engine's answers do not change, and #9381 stays the one owner of the refusals in kept code.
  - When #9381's refusals land, the pre-check is removed (a note on #9381, section 13).
  - ζ's node sets for non-label selectors enter the kept trampoline through ζ's node-set `Target` variant. If #9381 has landed by then, that variant maps to its `SupportTarget::Faces` on `BoundaryView::Realized`.
- **P22. `inverse_dynamics` on a body with a `solid`** answers "not built yet", naming plan 1's Q17 bookmark for `mass_properties`; its id is stamped at decompose. Bodies given `MassProperties` run. A stated decision, told to Leo.
- **P23. `reify-eval-compute` names no OCCT crate.**
  - It reads the kind ids of `brep` and `mesh` from the kernel slot of the member-kind table, through the instance crate's public seam (plan 1 supplies them there).
  - It declares plan 1's children by those ids (`reify-eval-core/src/declaration.rs::Declaration::new(kind: KindId)`).
  - It reads their results as `reify-ir` types: `TessellatedBody`, and the ordinal-set type, which plan 1 puts in `reify-ir`.
  - No kind of plan 2 calls plan 1's crate. So `reify-eval-compute` is not OCCT-touching, and plan 2 edits neither `scripts/occt-touching-crates.txt` nor the nextest OCCT lists.
- **P24. One corpus runner, in the instance crate** (5.1), with dev-dependencies on `reify-eval-geometry` and `reify-eval-compute`.
  - Plan 1 splits the kernel-free geometry-member row from the kernel slot, so a box-form source (`beam = box(...)`, `face(beam, "root")`) needs no kernel, and β₁ depends on plan 1's α, β and γ only.
  - Every word leaf lists the files it shares: `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`, and the host file `crates/reify-eval-instances/tests/corpus_runner/solving.rs`. Those leaves are ordered (14.3).

## 9. Preconditions, and what was verified

Verified at main `b0a9efd592` by reading; not run.

| Assumed | Checked how |
|---|---|
| The new reader has no compute route | read: `reify-expr/src/reader.rs::PendingReader` (`read`, `make`, `open`, `function_not_called`); `making.rs::in_function_body` |
| `solve_load_cases` is intercepted; undefined arguments skip the hook | read: `reify-expr/src/lib.rs`, the `"solve_load_cases"` arm with 5 or 6 arguments; `every_arg_defined` |
| `UnnumberedMake` is the pattern | read: `adapter/reader.rs` (`MadeAt::Unnumbered`) |
| Every compute target is a `ComputeFn`; the shell extraction is the 19th | read: `register_compute_fns` (18 strings); `shell_extract_compute.rs::register_shell_extract_compute_fns` |
| The shell solve does not read the extraction's value | read: `shell_solve.rs::build_slab_sdf` (a placeholder slab "only to drive the upstream node"); `engine_eval.rs::insert_shell_extract_upstream` (held, read only: under `Auto`/`Off` a failure becomes one Warning and the edge is dropped, "the FEA node proceeds"); `crates/reify-cli/src/main.rs` (the "misleading" Warning); #4244 (done) |
| The true relative residual | read: `reify-solver-elastic/src/linear_solve/system.rs::SpdSystem::relative_residual` (`pub(crate)`, "‖f − K·u‖₂ / ‖f‖₂"); the CG stop test in `solver.rs` |
| #9381's prerequisites | read in the task store: #9381 depends on #9119 and #9379, both pending; #9379 is transitively held behind #10510 and #10937 (#9379 → #9121 → #9093/#9091 → …), so ζ does not depend on #9381 (P21) |
| Where the runner's host is | read: `crates/reify-eval-instances/tests/corpus_runner/solving.rs::solving_host_and_kinds`; `crates/reify-eval-instances/Cargo.toml` (dev-dependencies) |
| A declaration names its kind by id | read: `reify-eval-core/src/declaration.rs::Declaration::new(kind: KindId)` |
| The tracked TractionLoad and BodyForce constructions | `git grep -n -E '\b(TractionLoad\|BodyForce)\s*\(' -- '*.ri' ':!crates/reify-compiler/stdlib'`: three files (P9) |
| The second intercept | read: `reify-expr/src/dual_eval.rs::is_intercepted_user_fn` |
| gmsh's init guard | read: `reify-kernel-gmsh/src/init.rs::ensure_initialized` (`static INIT: OnceLock<()>`) |
| The old engine catches panics at the boundary | read: `engine_compute.rs::call_compute_fn_guarded` (held, read only); `docs/invariants.md` INV-FEA-2; `reify-solver-elastic`'s `linear-solve-fault-injection` feature |
| The solver keeps no process state | read: only the progress context and test-only probes are thread-local; `std::thread::scope` in `solver.rs` and `assembly/global.rs`; `faer::Par::Seq` in the dense factorisations |
| Which families take prior state | read: `_prior_warm_state` unused in `buckling.rs`, `buckling_multi_case.rs`, `multi_case.rs`, `form_find.rs`, `membrane_load.rs`, `tensegrity_load.rs`; used as `CgWarmState` in `elastic_static.rs`; caches in `modal_ops.rs`, `dynamics_ops.rs`, `trajectory_ops.rs` |
| `iterations >= 0` constraints and their pins | read: `solver_elastic.ri`, `solver_buckling.ri`; pins in `harness_geometry_solver/solver_elastic_tests.rs`, `harness_mechanics/buckling_stdlib_compile.rs` |
| Undeclared writes | read: `modal_result.rs::MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE` (owner #7097); `result_topology.rs` (no production writer of `CarriedTopology`) |
| Targets on a body today | read: `elastic_static.rs::resolved_support_targets` skips `Target::Named`; `::realized_cantilever_bc_node_sets`; `support-realization-policy.md` R9, R10; `FeaSupportNotRealized` not in `crates/reify-core/src/diagnostics.rs` yet; no `BoundaryView` in `crates/` |
| Box-plane names | read: `elastic_static.rs::BOX_FACES` (`x_min` to `z_max`); `box_face_pressure` warns `FeaPressureFaceUnresolved` for any other face; `solid_body` is the only `BodySelector` constructor (`reify-compiler/src/builtin_families.rs`) |
| The decoders read only `Named` leaves | read: `stdlib_inputs/target.rs` (`Target::{Named, Resolved, ...}`); `modal_ops.rs::build_dirichlet_bcs`, `::displacement_at_trampoline` |
| `force_tet`, `require_hex_wedge` | read: `stdlib_inputs/elastic_options.rs`, declared ignored, owner #4746; the old engine passes `force_tet` true (`engine_build.rs`, read only) |
| In-process gmsh calls reachable from FEA | read: `elastic_static.rs` (production) calls `refine_marked_elements`, which calls `refine_volume_with_size_field` (`volume_refine.rs`); `mesher.rs`'s profile mesh is reached only from `engine_build.rs` via `sweep_classifier::build_swept_2d_mesh` |
| Buckling's reference load | read: `buckling.rs::reference_load` sums PointLoad forces to one total; `buckling/column.rs::end_load` applies it as the uniform traction of the total on the top face (`end_load_is_the_uniform_traction_of_the_total_load`) |
| `inverse_dynamics` patches mass properties from a kernel | read: `dynamics_ops.rs` (`query_body_mass_props_from_kernel`; bodies whose `solid` is a handle) |
| The crate rules | read: `scripts/crate-strata.json` (`kernel-crate-deps`, strata); `assert-crate-strata.py` allows same-stratum dependencies |
| The meshing types and worker | not on main: no `crates/reify-meshing`, no `crates/reify-mesh-worker`, no `MeshIdentity`. Built here (δ₁, δ₂) |
| printer.ri on the new engine | read: `docs/notes/instances-sources-that-stop-compiling.md` lists 129 refusal lines for it; λ uses copies |
| Cited test files | exist: `harness_cli/cli_eval_fea_load_kind_unsupported.rs`, `harness_ctor_conformance_survey/fea_load_retype.rs`, `disposition.rs`, `harness_cli/corpus_no_bare_scalar.rs`; `reify-ir/src/arg_acceptance.rs` cites #5800 |
| Plan 1's capabilities | plan 1's, listed once in section 10 |
| #12077, #11835, #11889 | pending |

## 10. Seams with other work (G4)

| Neighbour | Direction | What crosses | Owner | State |
|---|---|---|---|---|
| **The meshing plan ↔ plan 2** | carries its contract, by edge | D-A, D-J, S2, Q-c, C1 to C5, C9. Plan 2 builds the shared pieces (Q21). The meshing plan's old-engine remainders consume them, held | plan 2 builds; the meshing plan's narrowed tasks get edges onto δ₁, δ₂ and ι (13) | Q21 |
| Plan 1 | consumes | **Plan 2's dependencies on plan 1, by leaf, listed once:**<br>α: program-owned resources with declared concurrency;<br>β: description and selector values;<br>γ: the shared reader hook, the rule that a child is declared only when every argument is answered and defined, and the kernel-free geometry-member row split from the kernel slot;<br>δ: registering `reify-eval-instances` as OCCT-touching for the one runner;<br>ζ₁: measure kinds and `DeclaredTolerance`, with its contract sentence;<br>η: the mesh node;<br>θ: selectors and ordinals;<br>κ₂: the probe.<br>Also: the kind ids of `brep` and `mesh` in the member-kind table's kernel slot, read through the instance crate's public seam, and the ordinal-set type in `reify-ir` (P23); and χ, which lands every Part C and D edit | plan 1 | written in the same sitting |
| The support plan (#9379 to #9385) | shares | R9, R10 (`root` or `x_min`; any other label refused): their refusals in kept code are #9381's, its one owner; ζ's new-engine pre-check answers "not built yet" naming #9381 until they land | #9381 owns the refusals; ζ has no edge onto it (#9381 is transitively held). A note on #9381 removes the pre-check when its refusals land (P21). Notes on #9380, #9383 | pending |
| #11835 | consumes | host registration; the instance crate's seam | solve plan | pending |
| #12077 | consumes | the version step | #12077 | pending |
| υ #11859 | produces for | an FEA result readable under a trial; γ₂b's tolerance; the answer on a call inside a constraint; carrying a tolerance through a reading expression is υ's | #11859 gains edges onto β₁, γ₂b, ζ | pending |
| #11889 | produces for | counts the FEA kind until γ₂b, then the kind's judgement | γ₂b | pending |
| γ₂'s gate (filed with γ₂a and γ₂b) | escalates | the warm-against-cold note and the proposed rule | Leo | filed at decompose |
| #5800 | settles | the two loads | waits on η₁, η₂ | pending |
| #5313 | settles | items 1 to 4, the amendment | waits on ζ, η₁ (13 says how) | pending |
| #7081 | consumes | buckling's distributed reference vector, for BodyForce | η₂ waits on it | pending |
| #8994 (held) | adapts | a compute-target descriptor table | adapt second | held |
| #8266 (held) | carries | `Converged{0.0}` default in the kept builder | unchanged until #8266 | held |
| #8248 | adapts | partial results on a mid-loop refine failure | whichever lands second (P16) | pending |
| #9004 | adapts | where the compute functions live | adapt second | pending |
| #10551 | produces for | both pools and N; shipping the worker; progress's second hop; 5.9's list; documentation (P13) | #10551 | not authored |
| #10552 | produces for | ω | edge | pending |
| Q8 decision task | produces for | μ's counters | filed | new |

## 11. Boundary scenarios (G5: B + H)

**Facing the instance layer and the evaluator.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| F1 | A compute call never yields a placeholder | `solve_elastic_static(Steel_AISI_1045(), 1000mm, 100mm, 100mm, [], [], ElasticOptions())` on a host with no compute slot (its arguments are values that evaluate on the core today) | `no-kind-supplied`, `Unbuilt::ComputeCall`, naming the target | α |
| F2 | The call is a child at its place | Example 7 box form | a node at the call's chain; the cell's value is the child's; diagnostics joined | β₁ |
| F3 | Identical cantilevers share | two instances, equal arguments | one compute body run | β₁ |
| F4 | An unrelated edit runs nothing | Example 7, edit what `result` does not read | no compute body run | β₁ |
| F5 | A call inside a constraint is one FEA | `constraint max(von_mises(solve_elastic_static(...))) < 400MPa` | verdict and measure answered, one body run | β₁ |
| F6 | A failure blocks by the ref | supports leaving a rigid-body mode | the cell is blocked by the described failure | β₁ |
| F7 | An undefined argument declares nothing | a `length` answered undefined | no child; the call undefined with that class | β₁ |
| F8 | An unnumbered site | a compute call where the walk numbers none | `Unbuilt::UnnumberedCompute` | β₁ |
| F9 | `solve_load_cases` is a compute call | its 5-argument box form | one compute child; no per-case evaluation | β₂ |

**Facing the core.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| K1 | O11 per resource | make results, let go, drop the program | `fea_worker_is_dropped_before_its_program_drop_returns`; `gmsh_pool_workers_end_before_its_program_drop_returns` | β₁, δ₃ |
| K2 | O16 inside the workers | mesh A, B, A on one worker; B, A; A on a second | the three meshes of A bit-equal; a probe request (behind `fault-injection`) after each finds the options and model as before | δ₃ |
| K3 | Cancel stores nothing | end a request mid-solve; mid-mesh | no result; the solver stops at its next poll; the worker is ended | β₁, δ₃ |
| K4 | Progress | a solve | notes at the path; a last note | β₁ |
| K5 | Two places | the same call at two paths | equal answers | β₁, ε |
| K6 | A deterministic claim holds | debug re-run after θ | no claim false | θ |
| K7 | Return-last | an edit whose last result's true relative residual on this run's K and f is at or below `cg_tolerance`, with equal diagnostics | the same `Arc`; no reader runs again; an edit that fails the check returns the new result | γ₁ |
| K8 | Concurrency is real and harmless | N ≥ 2: two solves, two mesh requests, issued at once | both of each run at once (sections started before either ended); each answers as alone | β₁, δ₃ |
| K9 | The panic floor | a solve with `linear-solve-fault-injection` set to panic | a stored coded failure; the FEA worker serves the next solve | β₁ |

**Facing a mesh worker.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| W1 | No worker outlives reify | `a_mesh_worker_ends_when_reify_exits_without_running_destructors`: the test makes itself a subreaper (`PR_SET_CHILD_SUBREAPER`), runs a helper that starts a client with two workers, one hung by a fault carried in its request, then calls `std::process::exit` | `waitpid` returns for both workers, each ended by end of file on its own life pipe; no wall-clock bound is asserted | δ₂ |
| W2 | An unexplained crash is a passing fault | a request carrying the `segv` fault (`fault-injection` builds only) | `WorkerLost`, not stored; the path pending with the error; asking again, without the fault, succeeds on a fresh worker | δ₂ (client), δ₃ (core) |
| W3 | A passed deadline is the same fault | a request carrying the `hang` fault, with a short deadline from the host's setting | as W2; the worker ended | δ₂, δ₃ |
| W4 | What a request explains is stored | a body gmsh refuses; a body over the element budget | `MeshError::Geometry`; `BudgetExceeded`; stored; options and model as before | δ₁ (in process), δ₃ |
| W5 | The version, and no gmsh in the reify process | a pool added in a test, after a mesh request and an FEA solve, in `reify-eval-compute`'s tests (a dev-dependency on `reify-kernel-gmsh`) | the resource's version is the handshake's; gmsh is never initialised in the test process, as the test accessor on `init.rs::ensure_initialized`'s `OnceLock` shows; `reify-eval-compute`'s normal dependencies name no `reify-kernel-gmsh` | δ₃ |
| W6 | Cannot start is a dead resource | a host whose worker path names no binary | adding the pool leaves it dead; later sections answer `ResourceDead` | δ₃ |

**Facing a mesh.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| M0 | The sequence on a hand-built body | a hand-built `TessellatedBody` (`reify-ir` types only), in the kernel crate's own tests | one `EntityRef` per boundary node; every face ordinal owns a triangle; a face's closure holds its rim nodes | δ₁ |
| M1 | Ordinals only, on a real body | a plate with a hole, through plan 1's mesh node and the pool | one `EntityRef` per boundary node; no handle anywhere | ε |
| M2 | A face clamp has its rims | the hole's face ordinal on that plate | `face_closure_nodes` holds every node of both rims | ε |
| M3 | One mesh for equal bodies | two equal descriptions | one body run | ε |
| M4 | One enumeration | a face selected by plan 1's selectors | the same ordinal names its nodes in `MeshIdentity` | ε |
| M5 | One tessellation | the volume mesh's key | it reads plan 1's mesh node and nothing else of the shape | ε |

**Facing the solve.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| S1 | A trial runs cold | an FEA under a view after a warm run outside it | handed nothing | γ₁ |
| S2 | No tolerance before γ₂b | a warm result before γ₂b | `tolerance: None`; υ does not read it as exact; #11889's check counts the FEA kind and judges nothing | γ₁ |
| S3 | Targets that declare none | a κ target; a cache-keeping family | `tolerance: None`; the result claims nothing | κ |

**Facing a host.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| H1 | Program-owned | two cores of one program; a store handed between them | results read on the second; one pool | ε |
| H2 | Body adaptive alternates | an adaptive body solve | FEA-worker sections and pool requests alternate; partials per iteration; each remesh self-contained | ι |

## 12. Numeric premises checked (G6)

| Leaf | Premise | Basis |
|---|---|---|
| β₁ | With `deterministic: true`, the core's box-form `ElasticResult` equals the old engine's for the same source (`crates/reify-cli/tests/fixtures/fea_cantilever_deterministic.ri`) in every field except `iterations` and `warm_started` | identity: the same function, the same inputs, the serial path, a fresh cache. If it fails, β₁ escalates |
| γ₁ | A returned result is an acceptable solve of this run's system | its true relative residual ‖f − K·u‖/‖f‖ on this run's assembled K and f is at or below `ElasticOptions.cg_tolerance` (`linear_solve/system.rs::SpdSystem::relative_residual`); no new number. The CG stop test checks the recurrence residual instead, so this check is separate. Return-last costs the assembly plus one product |
| γ₂ | The size of the declared tolerance | no number asserted: γ₂a measures and the gate brings Leo the rule; a corpus maximum is not offered as a bound (a CG warm/cold gap scales with conditioning) |
| δ₃, K2 | Bit-equal meshes across workers and history | D-J and the option scope; within one process already guarded by `attributed_producer_output_is_reproducible_across_repeated_calls`; a difference is escalated as an O16 breach |
| δ₁, ε | `face_closure_nodes` holds a face's rim nodes (M0 on a hand-built body; M2 on the real plate) | exact by construction (C4 step 7; the meshing plan's m5); asserted as an invariant |
| ζ | A PointLoad on a vertex selector | applied at one node, a stress singularity: no accuracy bound is asserted; the signal is that the load reaches that node (nodal force sum equals the force) |
| ζ | A PressureLoad on a realized face | non-zero displacement with a positive component along the load at the face centroid; no bound |
| η₁ | TractionLoad(f, p, d) bit-equals PressureLoad(f, p, Fixed{d}), box and body | identity: the same `apply_traction_load` with `p·d`; the body case runs with `deterministic: true`, since above `PARALLEL_DOF_THRESHOLD` (`solver.rs`) the parallel path is not bit-stable |
| η₁ | BodyForce(80000 N/m³, −Z) on density 8000 kg/m³ bit-equals Gravity(10 m/s², −Z) | identity: the same `apply_body_force`; the products are exact in binary; `deterministic: true` |
| η₂ | λ under an axial TractionLoad of p on the column's top face bit-equals λ under a PointLoad of p·A, under `deterministic: true` | identity: `buckling.rs::reference_load` sums the loads to one total and `column.rs::end_load(total)` applies it on the top face, so both give the same `f`; p·A is exact (section 0.125 m square, p = 64 000 Pa, F = 1000 N). A traction off the top face, or one that is not axial, is refused with a code |
| η₂ | BodyForce in buckling bit-equals Gravity on the same column | identity on #7081's distributed path, as η₁ |
| λ | The copies' FEA values equal the old engine's | both run the copies with `deterministic: true`; every field except `iterations` and `warm_started` |
| μ | The sizing decides a value that holds the FEA constraint | the duty (#11859); class, not number |

## 13. Tasks filed or changed at decompose

- **Filed:**
  - the Q8 decision task (trigger: μ's counters), #12333;
  - the Q9 bookmark (naming P4's warning and the `reify cache` command), #12334;
  - the FDM bookmark, #12335;
  - the bookmark "multi-solid bodies in FEA on the core" (5.5), #12336;
  - γ₂ as three tasks (14.2): γ₂a #12315, the deterministic gate #12316, and γ₂b #12317.
- **Held behind #10510:** #8286, #8288, #8290, #8294, #8295 (Q21).
- **The meshing plan's tasks (Q21).** Each narrowed task has its text and `metadata.delivered_checks` rewritten, gains an edge onto the plan-2 leaf that now owns the shared piece, and is held behind #10510. #8291 and #8293 stay as they are (Q21).

  | Task | Narrowed to (held) | Edge onto | Notes |
  |---|---|---|---|
  | #8285 β | the old engine's in-process `MeshService`, its CLI signal BT3, and its edge on #6660 | δ₁, δ₂ | The text says the in-process `MeshService` impl lives in an engine-stratum crate, since `reify-kernel-gmsh → reify-meshing` would red `kernel-crate-deps`. The facade, `SizePolicy`, typed errors and `MESH_PIPELINE_VERSION` are δ₁'s and δ₂'s |
  | #8287 δ | the handle-keyed `BoundaryAssociation` extension (C6), the one handle conversion and the morph re-key | δ₁ | **Checks rewritten.** `mesh-identity` is dropped: δ₁ delivers `MeshIdentity` in `reify-ir`, not `crates/reify-meshing/src` (P6). `face-closure-resolver` is narrowed to `crates/reify-ir/src/boundary_attachment.rs` (the handle-keyed form), so δ₁'s `MeshIdentity::face_closure_nodes` in `geometry/mesh_identity.rs` does not satisfy it early |
  | #8289 ζ | `RemeshFactory` from the engine's store; `reify-solver-elastic` dropping gmsh (now at the switch) | ι | the request-taking refine variant is ι's |
  | #8292 ι | installing the worker into the old engine's `reify` and `reify-gui` (`with_mesh_service`) | δ₂ | the GUI bundle and `scripts/run-gui*.sh` go to #10551 |
  | #8291 θ | **unchanged, edges kept** (it waits on held #8290 and names held files) | none | A note: its budget item is delivered by δ₁, and only the default sizing policy D-D remains. Its check `code-MeshBudgetExceeded` is removed, since δ₁ mints that code (P18). Its other checks (`SizingTerm::Thickness`, `with_size_policy`, `MeshSizeBudgetBound`) stay, and δ₁ satisfies none of them. Told to Leo |
  | #8293 κ | **unchanged, edges kept** onto #8289 and #8292, and held through them | none | its text notes that on the core a pinned session is a held thing (O10) |

- **#5313.** First, list every task that depends on #5313 (`get_task` on each dependent), and settle each one's edge. Then rewrite #5313 to wait on ζ and η₁, and settle it against them.
- **#5800** waits on η₁ and η₂, and its held edge on #10552 is removed.
- **Edges:**
  - #11859 onto β₁, γ₂b, ζ;
  - γ₂'s gate onto γ₂a, and γ₂b onto the gate;
  - #10552 onto ω.
- **The implicit-body fixture** `tests/prd-gate/fixtures/implicit_solids_fea_body.ri` goes to plan 1's implicit-body decision task, as a note there.
- **Notes:**
  - onto #10551: 5.9, P13, the pools, shipping the worker, the shell Warning's text;
  - onto #9381: when its refusals land in kept code, plan 2's new-engine pre-check (`crates/reify-eval-compute/src/body_target_precheck.rs`) is removed in the same change, and the two "not built yet" entries are re-pinned to `FeaSupportNotRealized` and the R9 refusal;
  - onto #9380, #9383: P21;
  - onto #9004 and #8994: adapt second;
  - onto #7081: η₂ waits on it;
  - onto #11889: the FEA kind is counted until γ₂b supplies its judgement;
  - onto #8266: the default carries over unchanged.

## 14. Decomposition plan

### 14.1 Rules for every leaf

1. The corpus is the acceptance, and each leaf adds its word to `built.toml`.
2. Never an approximation: what is not built answers "not built yet" or `no-kind-supplied`, naming its owner.
3. Every engine call is in a section on its resource. **No new-engine section calls libgmsh in process.**
4. No held file is edited. The old engine's answers change only where P11 says. Expectations change only where a leaf names them (β₁'s constraint-count pins; η₁'s refusal test and the three load fixtures).
11. **Every word leaf lists the shared corpus files** it edits: `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`, and the host file `crates/reify-eval-instances/tests/corpus_runner/solving.rs`. Leaves that share them are ordered (14.3).
5. Each resource owes its O11 test, and each kind the two-places test.
6. No wall-clock bound in a test.
7. New gate tests are registered in the same change; run `assert-module-scc.py check`. A leaf that edits a verify-pipeline file pays the full gate (`scripts/verify-pipeline-guard.sh`).
8. Every new failure, note and warning has a code.
9. `metadata.files` names files.
10. A new crate is classified in `scripts/crate-strata.json` in its own diff.

### 14.2 The leaves

**Phase 0.**

- **α. A compute call refuses loudly.** (#12310) `adapter/unbuilt.rs::unbuilt_form` refuses a `UserFunctionCall` whose function has an optimized target with `Unbuilt::ComputeCall`, until β₁'s slot answers instead.
  *Files:* `crates/reify-eval-instances/src/adapter/unbuilt.rs`, `crates/reify-eval-instances/src/failure.rs`, the entry.
  *Signal:* F1's entry passes.
  *Prereqs:* none.

**Phase 1. FEA on its worker: box form.**

- **β₁. The compute variant, the compute slot, the FEA worker, and the elastic box form.** (#12311)
  - The compute variant on plan 1's shared hook, with the undefined-argument gate (5.3) and `Unbuilt::UnnumberedCompute`.
  - The host's compute slot, refusing at need time.
  - The FEA worker: concurrent up to N; the panic floor; progress and cancel.
  - The `reify-eval-compute` crate and the shared table (P1, P5).
  - The two box overloads of `solve_elastic_static`, with label selectors converted to `Target::Named` (P20).
  - `iterations` and `warm_started` degraded, and the two `iterations >= 0` constraints removed, with their pin tests updated.

  - `reify-eval-instances` gains its dev-dependency on `reify-eval-compute`, and the runner's host fills the compute slot (P24).

  Word `compute`.
  *Files:* root `Cargo.toml`, `Cargo.lock`, `scripts/crate-strata.json`, `crates/workspace-feature-union/Cargo.toml`, `crates/reify-eval-compute/` files, `crates/reify-eval/src/compute_targets/mod.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/target.rs`, `crates/reify-expr/src/reader.rs`, `crates/reify-expr/src/lib.rs`, `crates/reify-eval-instances/Cargo.toml`, `crates/reify-eval-instances/src/adapter/unbuilt.rs` (lifting α's refusal), `adapter/reader.rs`, `adapter/rounds.rs`, `adapter/drive.rs`, `core_seam.rs`, `member_kinds.rs`, `failure.rs`, `crates/reify-compiler/stdlib/solver_elastic.ri`, `crates/reify-compiler/stdlib/solver_buckling.ri`, `crates/reify-compiler/tests/harness_geometry_solver/solver_elastic_tests.rs`, `crates/reify-compiler/tests/harness_mechanics/buckling_stdlib_compile.rs`, and the shared corpus files (rule 11).
  *Signal:* the entry `example-7-cantilever-box` passes, its `deterministic: true` row equal to the old engine's (12); F2 to F8; K1 (FEA worker), K3, K4, K5, K8, K9.
  *Prereqs:* α; #12077; #11835; plan 1's α, β, γ.

- **β₂. The other box-form families, and box-form adaptive.** (#12312)
  - Multi-case, with the intercept bypassed under the new reader, both in `reify-expr/src/lib.rs` and in `dual_eval.rs::is_intercepted_user_fn`, which mirrors it. The two stay one rule.
  - Buckling and buckling multi-case.
  - The modal family, with the decoders in `modal_ops.rs` reading plan 1's label values.
  - Adaptive on the box form, in one FEA section (its lane needs no gmsh).
  - Each target runs cold (5.6).

  *Files:* `crates/reify-expr/src/lib.rs`, `crates/reify-expr/src/dual_eval.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/supports.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/loads.rs`, `crates/reify-eval/src/modal_ops.rs`, `crates/reify-eval-compute/` table file, the shared corpus files (rule 11).
  *Signal:* entries from `examples/buckling_column_smoke.ri`, `examples/fea_multi_case_bracket.ri`, one `modal_analysis` source and `tests/prd-gate/fixtures/dwr_cantilever_energy.ri` pass; F9.
  *Prereqs:* β₁.

- **σ. The shell extraction kind** (#12313) (P19). It carries the old behaviour exactly.
  - It is declared by a shell-routed box solve as its child, and runs on the FEA worker over the options and `build_slab_sdf(height)`.
  - Its value is unread on both engines; it only enters the FEA node's key.
  - Its only effects are its diagnostics and one failure: under `ShellForce.On`, a failed extraction's Error diagnostics fail the solve; under `Auto` or `Off`, a failed extraction adds one Warning, and the shell solve proceeds as today.
  - Its result keeps its own naming records.
  - No `elastic_static.rs` edit.

  *Files:* `crates/reify-eval-compute/` kind file, `crates/reify-eval/src/shell_extract_compute.rs` (a fold-free entry beside the fold), `crates/reify-eval/src/compute_targets/shell_solve.rs`, the shared corpus files (rule 11).
  *Signal:*
  - `examples/fea_shell_flexure.ri`'s shell solve passes, with its value equal to the old engine's under `deterministic: true`;
  - a forced extraction failure under `ShellForce.On` fails the solve by the ref;
  - under `Auto` the one Warning appears and the shell result is answered, as on the old engine.

  *Prereqs:* β₁.

- **γ₁. Warm start and return-last, for elastic statics** (#12314) (5.6). The true-residual check: `reify-solver-elastic` makes `linear_solve/system.rs::SpdSystem::relative_residual` public, re-exported from its `lib.rs`. The kind assembles this run's K and f, and calls it on last time's solution.
  *Files:* `crates/reify-eval-compute/` kind file, `crates/reify-eval/src/compute_targets/elastic_static.rs` (the assembly entry, beside the solver), `crates/reify-solver-elastic/src/linear_solve/system.rs`, `crates/reify-solver-elastic/src/lib.rs`, the shared corpus files (rule 11).
  *Signal:*
  - `fea_warm_answers_pass_the_true_residual_check_against_cold_along_a_chain_of_edits` passes;
  - #11889's check counts the FEA kind and judges nothing, until γ₂b;
  - K7, S1, S2.

  *Prereqs:* β₁; #11889.

- **γ₂. The size of the declared tolerance.** (#12315 measures; gate #12316; #12317 builds) One PRD leaf, filed as three tasks.
  - **γ₂a** measures warm against cold on every FEA entry and the chain, and commits `docs/notes/fea-warm-cold-spread.md` with the proposed rule.
    *Signal:* the committed note. *Prereqs:* γ₁.
  - **The gate** is a deterministic decision task (`task_kind='deterministic'`, `always_escalates`: no worktree, no agent). It carries the note to Leo.
    *Signal:* Leo's ruling, recorded on the gate. *Prereqs:* γ₂a.
  - **γ₂b** builds what he rules. FEA results declare plan 1's `DeclaredTolerance`, one bound per declared field, and the FEA kind supplies its judgement for #11889.
    *Files:* `crates/reify-eval-compute/` kind file.
    *Signal:* `computed_result_declares_its_tolerance`; #11889's check judges the FEA kind on the corpus's FEA entries and reports nothing; the solve plan's duty entry can read a declared tolerance.
    *Prereqs:* the gate; plan 1's ζ₁.

**Phase 2. The worker.**

- **δ₁. The gmsh sequence, the ordinal record, and the request types.** (#12318)
  - `run_mesh_topological` (C4) with the option scope over every option written and the model clear on every exit. Its `SizeSpec`, `GmshMeshError` and `MeshDiagnostics` live in `reify-kernel-gmsh`.
  - `init.rs` without `expect`, and a test accessor on `ensure_initialized`'s `OnceLock` (for W5).
  - The element budget (C4 step 6; P18): `BudgetExceeded`, and the one code `MeshBudgetExceeded`.
  - `MeshIdentity` and `face_closure_nodes` by ordinal (C5), in `reify-ir`.
  - `reify-meshing`'s `MeshRequest`, `MeshError` and `SizePolicy` (the user's `mesh_size` arm and today's default), and `MESH_PIPELINE_VERSION`.

  Tested in process, inside the kernel crate's own tests, on a hand-built `TessellatedBody` (`reify-ir` types only), since only `reify-kernel-occt` makes a real one. The real plate with a hole is ε's (M1, M2). Intermediate: unlocks δ₂, ε.
  *Files:* `crates/reify-kernel-gmsh/src/run_mesh.rs` (new), `crates/reify-kernel-gmsh/src/option_scope.rs` (new), `crates/reify-kernel-gmsh/src/init.rs`, `crates/reify-kernel-gmsh/src/lib.rs`, `crates/reify-ir/src/geometry/mesh_identity.rs` (new), `crates/reify-ir/src/geometry/mod.rs`, `crates/reify-meshing/` (new crate's files), `crates/reify-core/src/diagnostics.rs`, `scripts/crate-strata.json`, `crates/workspace-feature-union/Cargo.toml`, root `Cargo.toml`, `Cargo.lock`.
  *Signal (intermediate):* the tests `every_option_written_is_restored_on_every_exit`, `the_model_is_empty_after_every_exit_including_failures` and `a_body_over_the_budget_answers_budget_exceeded`; M0.
  *Prereqs:* none.

- **δ₂. The worker binary, the protocol, and the client** (#12319) (C9).
  - The protocol: frames, handshake, and wire forms of the Topological request and `MeshIdentity`.
  - A probe request and injected faults behind `fault-injection`, the fault carried in the request.
  - Cancel, the deadline, the crash boundary and respawn.
  - The life pipe (5.2).
  - The worker's `build.rs`: the tbb pin, then the gmsh rpath.
  - Test discovery: `REIFY_MESH_WORKER` reaches `reify-meshing`'s tests, the new crate's tests and the instance crate's corpus runner, through the gate's prebuild and the generated nextest environment. These are verify-pipeline files, so this leaf pays the full gate.

  Intermediate: unlocks δ₃.
  *Files:* `crates/reify-mesh-worker/Cargo.toml`, `crates/reify-mesh-worker/build.rs`, `crates/reify-mesh-worker/src/main.rs` (new), `crates/reify-meshing/src/protocol.rs`, `crates/reify-meshing/src/client.rs`, `scripts/crate-strata.json`, `crates/workspace-feature-union/Cargo.toml`, `scripts/gen-nextest-config.sh`, `scripts/reify_verify/build.py`, root `Cargo.toml`, `Cargo.lock`.
  *Signal (intermediate):* W1; the client half of W2 and W3; `a_worker_answers_the_same_request_identically_twice`.
  *Prereqs:* δ₁.

- **δ₃. The pool as a program-owned resource.** (#12320)
  - Concurrency N (P15). One worker spawned when the resource is added, giving the version and making "cannot start" a dead resource (W6).
  - Q20's `OutsideFailure` variant, with contract edit FE2 PROPOSED on its branch and escalated before merge.
  - The O11 test.

  *Files:* `crates/reify-eval-compute/` resource file, `crates/reify-eval-compute/Cargo.toml` (a dev-dependency on `reify-kernel-gmsh`, for W5), `crates/reify-eval-core/src/failure.rs`, `docs/evaluation-core-contract.md` (FE2, PROPOSED).
  *Signal:* K1 (pool), K2, K3 (mesh), K8 (mesh), W2, W3, W4, W5, W6; FE2 escalated.
  *Prereqs:* δ₂; #12077; #11835; plan 1's α.

**Phase 3. The body form and the loads.**

- **ε. The volume mesh.** (#12321) It reads plan 1's mesh node, declared by `KindId` (P23). One `Mesh` request goes to the pool. The key reads `element_order`, `mesh_size` and `MESH_PIPELINE_VERSION`. This is the first leaf whose corpus entries need a mesh; they reach the worker through δ₂'s `REIFY_MESH_WORKER`. Word `volume-mesh`.
  *Files:* `crates/reify-eval-compute/` kind file, the shared corpus files (rule 11).
  *Signal:* the entry `plate-with-hole-volume-mesh` passes; M1 to M5 (M1 and M2 on the real plate), H1, K5.
  *Prereqs:* δ₃; plan 1's η and θ.

- **ζ. The body form, with targets resolved** (#12322) (5.5).
  - Label targets: `root`/`x_min` and the tip load run through the kept code as today. Before the kept trampoline is called, the compute kind answers "not built yet" naming #9381 for a label on a body other than `root` or `x_min` and for a PinnedSupport on a realized face (P21).
  - Non-label selectors go through plan 1's ordinals to a node-set `Target` variant (P20).
  - A PointLoad on a vertex selector.
  - PressureLoad on a realized face.
  - A multi-solid body selector answers "not built yet", naming the bookmark filed in section 13.
  - **An adaptive call on a body answers "not built yet" naming ι, before the kept trampoline is called.** Given a realized mesh, the trampoline would run its gmsh-realized lane in process.
  - The trampoline gains a mesh-taking entry beside its `ComputeFn`.
  - It lists the fixtures whose numbers move under `mesh_size`.

  Word `fea-body`.
  *Files:* `crates/reify-eval/src/compute_targets/elastic_static.rs`, `crates/reify-eval/src/compute_targets/multi_case.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/target.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/supports.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/loads.rs`, `crates/reify-eval-compute/` kind file, `crates/reify-eval-compute/src/body_target_precheck.rs` (new), the shared corpus files (rule 11).
  *Signal:*
  - the entry from `crates/reify-eval/tests/fixtures/fea_body_cantilever.ri` passes unchanged;
  - the two refusal shapes (`support_policy_body_tip_target.ri`, `support_policy_body_pinned_root.ri`, run on the core) answer "not built yet" naming #9381, and the old engine's answers for them are unchanged;
  - the entries `hole-face-clamp-by-a-predicate-includes-rims`, `point-load-on-a-vertex-selector` and `pressure-on-a-realized-face` pass;
  - `SelectorNoMatch` names the selector;
  - an adaptive body call answers "not built yet" naming ι, and the process never initialises gmsh (W5's accessor).

  The two adaptive body fixtures are ι's signal. The implicit one goes to the implicit-body decision task.
  *Prereqs:* β₁; ε; plan 1's θ.

- **η₁. TractionLoad and BodyForce apply in elastic and multi-case solves.** (#12323)
  - `direction` parameters (P9; Q19): `BodyForce.direction` as `Gravity`'s, with its default; `TractionLoad.direction` required.
  - The box path on both engines (P11): a face outside the box planes is warned, with a sibling of `FeaPressureFaceUnresolved`, and not applied; a BodyForce means the whole box.
  - The body path on the core.
  - `stdlib_inputs/loads.rs::honoured_kind` drops the refusals on those paths.
  - It updates `cli_eval_fea_load_kind_unsupported.rs` and the "owned by #5800" cite in `reify-ir/src/arg_acceptance.rs`.
  - It adds `direction` to the TractionLoad construction in each of the three tracked fixtures that make one (P9), keeping their pins.

  Word `distributed-loads`.
  *Files:* `crates/reify-compiler/stdlib/fea_multi_case.ri`, `crates/reify-eval/src/compute_targets/stdlib_inputs/loads.rs`, `crates/reify-eval/src/compute_targets/elastic_static.rs`, `crates/reify-eval/src/compute_targets/multi_case.rs`, `crates/reify-cli/tests/harness_cli/cli_eval_fea_load_kind_unsupported.rs`, `crates/reify-ir/src/arg_acceptance.rs`, `crates/reify-core/src/diagnostics.rs`, `tests/prd-gate/fixtures/dcr_load_ctor_dimension_silent.ri`, `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_after.ri`, `tests/prd-gate/fixtures/migration_v0_3_load_magnitudes_before.ri`, and, if their recorded dispositions name the argument list, `crates/reify-compiler/tests/harness_ctor_conformance_survey/disposition.rs` and `tests/prd-gate/struct-ctor-conformance-probe-set.json`; the shared corpus files (rule 11).
  *Signal:*
  - the identity entries of section 12 pass on box and body (`deterministic: true`);
  - `reify eval` on a box scene with a TractionLoad (with its `direction`) prints a non-zero stress where it exited 1 before;
  - the three fixtures keep their pinned dispositions with `direction` added: `dcr_load_ctor_dimension_silent.ri` still exits 1 by design, for its bare scalars (pinned by `fea_load_retype.rs`, `disposition.rs`, `corpus_no_bare_scalar.rs`);
  - a TractionLoad without `direction` is a missing-argument error.

  *Prereqs:* ζ.

- **η₂. TractionLoad and BodyForce apply in buckling** (#12324) (P10).
  - An axial TractionLoad on the column's top face is summed into `reference_load`'s total and applied by `end_load`.
  - A traction off the top face, or one that is not axial, is refused with a code.
  - BodyForce goes through #7081's distributed reference vector.

  *Files:* `crates/reify-eval/src/compute_targets/buckling.rs`, `crates/reify-eval/src/compute_targets/stdlib_inputs/loads.rs`, `crates/reify-core/src/diagnostics.rs`, the shared corpus files (rule 11).
  *Signal:* the entries `buckling-traction-equals-its-total-as-a-point-load` and `buckling-body-force-equals-gravity` pass, both bit-equal under `deterministic: true` (section 12); the refusal entry passes.
  *Prereqs:* η₁; #7081 (needed for BodyForce only).

**Phase 4.**

- **θ. Probes.** (#12325) gmsh: the volume mesh made twice on fresh workers and in both orders, keyed to the gmsh version. The FEA: a cold `deterministic: true` box solve in two fresh processes, keyed to the kind's VERSION (P4). The shell extraction, keyed to its VERSION.
  *Files:* `docs/notes/gmsh-fea-probe-report.md` (new), the claim sites.
  *Signal:* the committed report; K6.
  *Prereqs:* ε; β₁; σ; plan 1's κ₂.

- **ι. Body-form adaptive across both resources** (#12326) (P16). Kept code gains request-taking refine variants beside the in-process ones; the old engine's lane is unchanged. Partials; the display-refresh measurement. Word `adaptive-body`.
  *Files:* `crates/reify-solver-elastic/src/adaptive.rs`, `crates/reify-solver-elastic/src/volume_refine.rs`, `crates/reify-eval/src/compute_targets/elastic_static.rs`, `crates/reify-eval-compute/` kind file, `docs/notes/fea-partial-display-refresh.md` (new), the shared corpus files (rule 11).
  *Signal:*
  - the entries from `crates/reify-eval/tests/fixtures/fea_body_cantilever_adaptive.ri` and `fea_body_cantilever_adaptive_refined_vs_seed.ri` pass, and ζ's "not built yet" for them is lifted;
  - H2;
  - `solve_elastic_static_body_e2e.rs::body_adaptive_solve_runs_the_gmsh_realized_localized_lane` still passes.
  *Prereqs:* ζ; γ₁; δ₃.

- **κ. The other value-only targets.** (#12327)
  - The tensegrity targets iterate cold and claim nothing.
  - `inverse_dynamics` runs for bodies given `MassProperties`; a body with a `solid` answers "not built yet" (P22).
  - The trajectory targets run cold.

  *Files:* `crates/reify-eval/src/compute_targets/mod.rs`, `crates/reify-eval-compute/` table file, the shared corpus files (rule 11).
  *Signal:* one entry per family passes; S3.
  *Prereqs:* β₁.

**Phase 5.**

- **λ. End to end.** (#12328) Example 7 in its body form. Corpus copies of printer_v01's `GantryFea` and `AFrame` as roots, with the materials they need, set to `deterministic: true`.
  *Files:* corpus entries, the shared corpus files (rule 11).
  *Signal:* the entries `example-7-cantilever-body`, `printer-gantry-fea-copy` and `printer-aframe-copy` pass, with values equal to the old engine's on the same copies (12).
  *Prereqs:* β₂; ζ; γ₁; plan 1's ζ₁ (`AFrame` reads `volume(body)`).

- **μ. The FEA-driven sizing, the consumer #8422 named.** (#12329) A copy of `AFrame`'s pillar stub with sizes written `auto`, a stiffness constraint read from the FEA, and `minimize` of mass. It commits the core's counters, for the Q8 task.
  *Files:* a corpus entry; `docs/notes/fea-in-the-loop-cost.md` (new); the shared corpus files (rule 11).
  *Signal:* the entry passes with the searches; the committed counters.
  *Prereqs:* λ; #11859.

- **ν. FE1 and the switch list.** (#12330) FE1 is PROPOSED. Once Leo approves its wording with this plan, it goes through the merge queue with its amendment-log row. Notes onto #10551 (5.9, P13).
  *Files:* `docs/evaluation-core-contract.md`.
  *Signal:* the amended sentence on main.
  *Prereqs:* ζ.

- **ω. Close.** (#12331)
  *Signal:* the committed header.
  *Prereqs:* every other leaf.

### 14.3 Order

- α and δ₁ start at once.
- β₁ follows α, #12077, #11835 and plan 1's α, β and γ.
- After β₁: β₂, σ, κ, and γ₁ (once #11889 lands).
- γ₂a follows γ₁, the gate follows γ₂a, and γ₂b follows the gate and plan 1's ζ₁.
- δ₂ follows δ₁, and δ₃ follows δ₂, #12077, #11835 and plan 1's α.
- ε follows δ₃ and plan 1's η and θ.
- ζ follows β₁ and ε.
- **The word leaves serialise on the shared corpus files** (rule 11), in the order β₁, β₂, σ, κ, γ₁, ε, ζ, η₁, η₂, ι, λ, μ. Each later leaf in that order gains an edge onto the one before it where their prerequisites do not already order them.
- η₁ follows ζ, and η₂ follows η₁ and #7081.
- θ follows ε, β₁, σ and plan 1's κ₂.
- ι follows ζ, γ₁ and δ₃.
- λ follows β₂, ζ, γ₁ and plan 1's ζ₁.
- μ follows λ and #11859, which waits on β₁, γ₂b and ζ.
- ν follows ζ.
- ω is last.

The longest chain: δ₁, δ₂, δ₃, ε, ζ, η₁, η₂.


### 14.4 What the decomposition changed

Filed on 2026-12-17 by an agent team (session team-reify-10611-1785914): three seats checked every leaf against main, a critic read the assembled tasks, and Leo ruled what was theirs to rule. Where a task differs from the text above, this section says so, and the task is right. Nothing here changes an expected answer.

- **Rulings Leo made at decompose (2026-12-17).** η₂ builds buckling's distributed reference load itself, in kept code, with no edge onto #7081 ("Leaf builds it; #7081 narrowed (Recommended)"; Leo first asked what was in #7081's chain: 18 open tasks behind #10510 and the GUI hold #10937). A PointLoad whose selector picks other than exactly one vertex is refused with a code ("Refuse with a code"), and a `closest_vertex` selector is filed after plan 1's θ.
- **Word leaves are ordered by file locks, not by edges.** 14.3's chain of ordering edges was not wired: it would have put ε behind γ₁ and #11889. The shared corpus files, now including `geometry_host.rs`, are in each word leaf's metadata.files, as plan 1 and the solve plan do. The longest chain is therefore δ₁, δ₂, δ₃, ε, ζ, η₁, η₂ as 14.3 says, with β₁ before δ₃ (below).
- **Edges changed.** δ₃ on β₁ (it edits the crate β₁ creates; W5 needs an FEA solve); γ₂a on ζ (the measurement covers the body form); γ₂b on plan 1's κ₁ (the FEA kind supplies `Kind::compare`); λ on #11838 (F5's measure half moved to λ); η₂ no longer on #7081.
- **#5313** is settled by ζ and η₁: it waits on both, its edge onto held #8288 is removed, and its delivered check is re-aimed at ζ's corpus entry. Its dependents #4371, #7143 and #8294 keep their edges, with notes.
- **The meshing plan's tasks** were narrowed and held as section 13 says; their checks that δ₁ or δ₂ satisfy were dropped, and #8292's GUI and `run-gui*` checks moved to #10551.

By leaf (each also in that task's text):

- **α** (#12310):
  - F1's `[[expect]]` is the failure code only (`no-kind-supplied`), not the `Unbuilt` variant; name the entry's files (`crates/reify-eval-instances/tests/corpus/other/<name>.{ri,toml}`). β₁ adds a runner setting that empties the compute slot, and F1's entry uses it so it keeps passing after β₁.
- **β₁** (#12311):
  - Move F1's entry onto the new empty-compute-slot setting (the one exception to editing another leaf's entry).
  - F5 is narrowed to "the verdict answered, one body run". Its measure half needs the solve plan's measure node (#11838) and moves to λ, which depends on #11838.
  - K9's Given becomes "a target registered by the test whose `ComputeFn` panics, called through the compute table": the solver's fault probe is thread-local and the solve runs on the worker's thread.
  - S2's "υ does not read it as exact" is removed (it is #11859's to show): S2 is "the result declares no tolerance". Same for S3 (κ).
  - β₁ adds the runner setting that empties the compute slot (F1 keeps passing with it).
  - Name the new crate's files as you create them; metadata.files lists only `crates/reify-eval-compute/Cargo.toml` and `src/lib.rs` up front.
- **σ** (#12313):
  - "No `elastic_static.rs` edit" means no behaviour edit: `extract_shell_route_params` is `pub(crate)` and needs its visibility widened (or moved into `shell_solve.rs`).
  - `shell_extract_compute` is a private module of held `crates/reify-eval/src/lib.rs`: do NOT edit lib.rs. Reach the new entry through a `pub use crate::shell_extract_compute::<entry>;` in kept `compute_targets/shell_solve.rs` (`compute_targets` is already `pub mod`; lib.rs already re-exports two items of that module the same way).
- **γ₁** (#12314):
  - S2 is "the result declares no tolerance; #11889's check counts the FEA kind and judges nothing" ("υ does not read it as exact" is #11859's).
- **γ₂a** (#12315):
  - Depends on ζ as well: the measurement covers β₁'s and ζ's elastic-static entries and the chain (body meshes are worse conditioned, so box-only data would not bound them; the other families run cold).
- **γ₂b** (#12317):
  - The signal clause "the solve plan's duty entry can read a declared tolerance" is removed: that entry is #11859's, and #11859 waits on γ₂b. Stand-in: a declared tolerance on an FEA result is readable through the instance crate's public seam (a test in `reify-eval-compute`).
  - Depends on plan 1's κ₁: the FEA kind supplies `Kind::compare`, the method κ₁ makes of #11889's judgement.
- **δ₁** (#12318):
  - Add a fallible entry in `init.rs`, and make the old `ensure_initialized` a one-line panicking wrapper over it (one `OnceLock`, the same panic message), so its four old-engine callers are unchanged (rule 4) and the literal `ffi::initialize().expect(` is gone. W5's accessor is a `pub fn` over a module-level static (behind a feature if wanted), since other crates read it.
  - Widen `mesh_size_scope.rs::MeshSizeScope` into the option scope rather than adding a second guard beside it (heuristic 11; #8285's own note).
  - W4's Geometry case: no fixture is known that gmsh refuses in bounded time (candidates spin). δ₁ carries W4's budget case only; the Geometry case is a fault carried in the request (`fault-injection`) that makes the worker answer `Geometry`, at δ₂/δ₃.
  - New crates depend on `workspace-feature-union` and `scripts/workspace-feature-union.py check` passes; the union manifest is not in metadata.files.
  - `MeshBudgetExceeded` here answers at once; #8291 (held) will later put a regeneration loop in front of it.
- **δ₂** (#12319):
  - With no worker binary (a plain `cargo test` in a lane), the pool is dead (W6's path) and volume-mesh entries answer `ResourceDead`, never a hang or a panic. The gate's prebuild enables `fault-injection`; release packaging does not.
  - W4's Geometry case is a fault carried in the request that makes the worker answer `Geometry` (no real fixture fails in bounded time).
- **δ₃** (#12320):
  - If you edit a file of `crates/reify-eval-core/src/` that a skill's coverage record (`.claude/skills/*/coverage.toml`) lists, re-run that skill's check and set the blob ids in the same change (its "Re-confirming the record"). `tests/infra/test_skill_coverage_records.sh` fails the merge gate otherwise, naming each such skill, even for a comment edit.
  - Now depends on β₁, which creates `crates/reify-eval-compute` and the FEA solve W5 needs. δ₃ adds the crate's normal dependency on `reify-meshing` (`Cargo.lock` too).
  - K2 is the first evidence for the Topological arm's reproducibility; the cited in-process guard covers a different producer.
- **ε** (#12321):
  - No `.ri` source can declare a volume mesh before ζ (it is declared by the compute node). ε's signal is runner scenario tests that declare the volume-mesh kind directly over a body's `mesh` child with explicit `element_order` and `mesh_size` (M1 to M5, H1, K5). The entry `plate-with-hole-volume-mesh` moves to ζ; ε still registers the word `volume-mesh`.
  - The pool is added to the one program in `geometry_host.rs` (plan 1 rule 12: one program per OCCT-touching test binary).
- **ζ** (#12322):
  - #5313 closes once ζ, η₁ and the closest_vertex task land, so its owner cites in kept code move: `stdlib_inputs/loads.rs::REALIZED_PRESSURE_OWNER` (the old engine's realized-PressureLoad refusal) and its pinned `Some(5313)` rows (loads.rs, elastic_static.rs) re-point to #10551 as named expectation changes; the "Bmig2-consume (#5313)" comments (elastic_static.rs, target.rs, modal_ops.rs, stdlib/fea_multi_case.ri) become provenance ("introduced by #5313"). After ζ, `git grep '#5313' -- crates` finds no owner cite.
  - The count refusal's code lives where the failure is raised (`reify-eval-compute`, or `reify-core/src/diagnostics.rs`, which is in this task's files).
  - The pre-check answers "not built yet" naming #9381 for "a SUPPORT whose target is a label other than `root` or `x_min`" and for a PinnedSupport on a realized face; a load's label (the tip PointLoad of every body fixture) goes through the kept code as today.
  - Leo, 2026-12-17: a PointLoad whose selector picks other than exactly one vertex is refused with a code naming the selector and the count ("Refuse with a code"). The label path (`vertex(b, "tip")`) works as today. The entry `point-load-on-a-vertex-selector` asserts that refusal (with `vertices(b)`) and the label case.
  - The entry `plate-with-hole-volume-mesh` is ζ's (moved from ε).
  - "The process never initialises gmsh" is asserted in a `reify-eval-compute` test, where the `reify-kernel-gmsh` dev-dependency is.
  - The load decoder `stdlib_inputs/loads.rs` is shared by both engines: split `LoadPath::ElasticRealized` into an old-engine arm and a core arm (or gate on the new mesh-taking entry), so the old engine's realized refusals stay. The mesh-taking entry takes plain node sets and maps them to `Target` internally (`stdlib_inputs` is crate-private).
  - A body selector on a single-solid body (`solid_body(b, "all")`) gives the solid (ordinal 0); ζ resolves it, since plan 1's θ carries face, edge and vertex sets only.
- **η₁** (#12323):
  - Two Rust tests build a TractionLoad without `direction` and change by name: `crates/reify-compiler/tests/harness_geometry_solver/solver_elastic_static_stdlib_compile.rs` and `crates/reify-eval/tests/harness_fea_solver_e2e/fea_loads_stdlib_smoke.rs` (rule 4's named expectations gain them). Update `FeaLoadKindUnsupported`'s doc in `reify-core/src/diagnostics.rs`.
  - The old engine's realized Traction/BodyForce refusal stays; its cite moves from #5800 to #10551 (the switch deletes that path), so it never names a closed task.
- **η₂** (#12324):
  - Gravity in buckling moves from refused to applied, by Leo's ruling of 2026-12-17; the old engine's Gravity-in-buckling answer changes with it (buckling.rs is shared). Rule 4's named expectation changes for this leaf: `crates/reify-cli/tests/harness_cli/cli_eval_fea_load_kind_unsupported.rs::eval_refuses_a_gravity_load_on_buckling_naming_its_owner`, the `("Gravity", BucklingColumn, Some(7081))` row of `stdlib_inputs/loads.rs::every_load_kind_on_every_path_is_applied_or_refused_naming_its_owner`, and the refused-kinds loop in `compute_targets/buckling.rs`'s tests. Pressure stays refused naming #7081.
  - Leo, 2026-12-17 ("Leaf builds it; #7081 narrowed (Recommended)"): η₂ has NO dependency on #7081. It builds the distributed reference load in buckling itself, in kept code (`compute_targets/buckling.rs`, `buckling/column.rs`, `stdlib_inputs/loads.rs`): Gravity and BodyForce assembled into the reference vector `f` with `reify-solver-elastic`'s existing `boundary/neumann.rs::apply_body_force`. If the critical-load report (today lambda times a scalar total, `reference_load`) has no clean meaning for a distributed load, escalate with the options before choosing. #7081 keeps its supports (A1), PointLoad point/direction (A2) and Pressure, and adapts second.
  - The traction identity (section 12) holds on today's buckling code, which η₂ lands on: `reference_load` sums the loads and `column.rs::end_load` applies the total on the top face. #7081 later maps a PointLoad at its point; it adapts that test when it lands.
  - The section-12 identity "BodyForce in buckling bit-equals Gravity on the same column" is now on η₂'s own distributed path.
- **θ** (#12325):
  - Name in metadata the probe test, its helper binary, the one home of the passed claims (a data file in `reify-eval-compute` keyed to the gmsh version and the kinds' VERSIONs, as plan 1's κ₂ does), and the kind files whose claim reads it; register the new gate test in the same change.
- **ι** (#12326):
  - If plan 2's θ (the probes) has landed, re-run its volume-mesh probe at the new `MESH_PIPELINE_VERSION` in this change, or state that the kind's claim lapses until it is re-probed.
  - The body remesh sends a size field: no upstream leaf carries it. ι adds the `Field` sizing arm to `reify-meshing` (`src/lib.rs`), its wire form (`src/protocol.rs`, a `PROTOCOL_VERSION` bump), the worker's handling (`reify-mesh-worker/src/main.rs`) and the PostView field in the Topological sequence (`reify-kernel-gmsh/src/run_mesh.rs`, a `MESH_PIPELINE_VERSION` bump). The field path needs the PostView at one thread or it deadlocks (#8285's record).
- **κ** (#12327):
  - S3 is "the result declares no tolerance".
- **λ** (#12328):
  - Name the comparison mechanism with the old engine: the values `reify eval` prints at the leaf's commit (run by hand, never in process: plan 1 rule 12), written into the entries as expectations at printed precision, the claim weakened to "equal at printed precision". The modal calls rest on `Par::Seq` (`ModalOptions` has no `deterministic`).
  - Carries β₁'s F5 measure half ("a call inside a constraint: verdict and measure answered, one body run"); depends on #11838 (the solve plan's measure node).
- **ν** (#12330):
  - FE1 lands as written (approved); the text "FE1 is PROPOSED" in 14.2 is stale against the Status line.

## 15. Open questions (tactical; decided by the leaf named)

1. How the solver's `'static` progress sink reaches the borrowed `Section` (β₁).
2. The runner's row form for an FEA value, and how it says "every field but `iterations` and `warm_started`" (β₁).
3. The names of `Unbuilt::ComputeCall`, `Unbuilt::UnnumberedCompute`, Q20's variant and the new codes (α, β₁, δ₃).
4. The setting keys for both N, the deadline and the budget, and where the corpus host sets them (β₁, δ₃).
5. Whether ζ's mesh-taking entry is a second public function or a narrowed `ComputeFn` (ζ).
6. Whether the life pipe is a dedicated descriptor or stdin with a watcher (δ₂).

## 16. What is not settled, and what would settle it

- **The size of the declared tolerance.** Settled by Leo at γ₂'s gate.
- **Bit-reproducibility across workers and processes.** Settled by K2 and θ.
- **A shared thread budget for overlapping parallel solves** (P2's cost). Settled by a measurement when it shows.
- **Memory per worker at N** (P15's cost). Settled by #10551.

## 17. Design invariants (G7)

| Invariant | Where it bears | How it is met |
|---|---|---|
| `nothing-vacuous-and-unowned` | uncarried targets; body adaptive before ι; multi-solid body selectors; `inverse_dynamics` with a `solid` | each answers "not built yet" or `no-kind-supplied`, naming its owner |
| `undef-has-provenance` | `iterations`, `warm_started`; an undefined argument | degraded with a reason; the call undefined with the argument's class |
| `error-severity-exits-nonzero` | FEA and mesh failures; a caught panic | stored described failures that block their readers |
| `declared-intent-consumed-or-diagnosed` | `mesh_size` on a body; `direction`; a label other than `root`/`x_min`; a selector that matches nothing; a TractionLoad with no `direction`; a face the box lacks | honoured (ε, η₁); "not built yet" naming #9381 on the new engine (`FeaSupportNotRealized` once #9381 lands); `SelectorNoMatch`; the coded warning |
| `indeterminate-attributable-transient` | cancel; Q20's worker loss | nothing stored; pending with the error; asking again retries |
| `placeholders-owned-and-loud` | a compute call's placeholder body | never evaluated (α, β₁) |
| `diagnostics-carry-codes` | every new refusal, warning and error | rule 8 |
| `declared-param-reaches-kernel` | the loads' `direction`; `mesh_size`; `force_tet`, `require_hex_wedge` | honoured, or declared ignored with owner #4746 |
| `result-fields-populated-or-owned` | `iterations`, `warm_started`; `ModalResult.topology` | degraded with a reason, the constraints removed; left out of the value, owned by #7097 |
| `module-sccs-only-shrink` | the new crates and the adapter | rule 7 |
| `delegating-kernels-forward-every-capability` | none | |
