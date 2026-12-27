# Geometry on the core

**Status:** APPROVED by Leo on 2026-12-16 ("Approved", escalation esc-10611-1). Decomposed on 2026-12-17 into tasks #12293 to #12309 (section 12.2 gives each leaf's id; section 12.4 says what the decomposition changed, including four rulings Leo made that day), with the decision task #12332 (implicit bodies), the bookmarks #12337 (Manifold) and #12338 (the old engine's other geometry checks), and #12339 (`closest_vertex`); manifest `docs/prds/geometry-on-the-core.capability-manifest.md`. He approved the proposed contract wording as "Approve; three come back if changed": plan 1's E1, E3, E5, E6, E7 and E8 and plan 2's FE1 land as written, each by its leaf; plan 1's E2 and E4 and plan 2's FE2 are approved as the starting words, and the leaf that builds each brings him any change before it merges (E2 comes back once task #12077's words are ruled). This is plan 1 of migration step 5 of the new evaluation core. It was produced by the design sitting of task #10611 (escalation esc-10611-1, session team-reify-10611-1188760), which also produced the sibling plan, `docs/prds/fea-on-the-core.md` (meshing with gmsh, the FEA compute kind, loads); this PRD calls it "plan 2". Leo ruled every design question of plan 1 in that sitting and on the two plans' drafts the same day; section 7 quotes each ruling. Reviewers read earlier drafts against main `00257efef8` and `b8c32ea6a3`; this text carries the design session's decision on each of their findings. **Amended 2026-12-17** on Leo's ruling R-D (7.1): `Core::drain` promises nothing about releases and is removed, and the program gives the wait for them (5.2 rule 7, D28, scenario K3, leaf α, open question 11).

**Contract:** `docs/evaluation-core-contract.md` ("the contract"). **Core plan:** `docs/prds/evaluation-core.md`. **Instance plan:** `docs/prds/instances-on-the-core.md`. **Solve plan:** `docs/prds/solve-on-the-core.md`. A task of another plan is cited by its number. Greek labels in sections 10 to 13 are this PRD's own leaves; the other plans use the same letters for other things.

**Code anchors:** by symbol or file. Statements about the workspace were verified at main `b0a9efd592` and `b8c32ea6a3` (2026-12-16) by reading code and task records; nothing was built or run. Re-locate at implementation time. The `geometry_ops` cites of D8, section 8's old-lowering row, section 11 and leaf ε were re-pathed at main `ca664d8474` (task #13096): selector-resolution-factoring moved the per-family functions into `crates/reify-eval/src/geometry_ops/compile/`, and its κ #9297 replaced their dispatch tables with one exhaustive match per family.

## 1. Goal

The node kinds that make, measure, draw and export geometry on the new evaluation core, with OCCT as the kernel. Today a geometry member on the new engine answers the failure `no-kind-supplied`, and every reader of it is blocked. When this PRD closes, a design that builds solids from primitives, booleans, transforms, modifiers and selectors is evaluated on the new kinds: its constraints over measured shapes have verdicts, its bodies are listed for drawing with their transforms and for export, its meshes and exports are made, and nothing holds a kernel number or a definition's name in a value or a key.

No Reify surface uses the new engine until the session layer switches them in one release (task #10551). So what can be observed when this lands is in the merge gate and in committed notes:

- Of the four corpus entries that wait on the word `geometry`, two pass as written; one moves to the bookmark of section 11, on which the capstone waits (Q17); one also needs solve leaf υ's word and waits for υ.
- Contract Examples 2 and 6 run as corpus entries. In Example 6 the union of two placed pegs has the volume of both, and moving one peg changes the parent's display list with no kernel work.
- A real design, `designs/litter_tray/bottom_deck.ri`, is evaluated on the new core: each constraint's verdict, its display list, its mesh and a STEP export.
- A committed note measures how long a background OCCT call holds up urgent work on the litter-tray top deck, and a decision task carries the numbers to Leo.
- A committed table records which OCCT operation families are bit-repeatable at the loaded OCCT version; kinds claim determinism for those families only.
- The contract says what Leo ruled (section 6).

## 2. Background

Leo asked for this design on 2026-11-26 (task #10611). He ruled three directions for it on 2026-12-15 (the engine's version at the section, task #12077; obligation O16 binding the section; obligations O13 and O17) and twenty-four questions on 2026-12-16 (Q1 to Q15 in the sitting, Q16 to Q24 on the two plans' drafts). Section 7 quotes all of them.

Six rulings shape this plan most:

- **The program owns each kernel** (Q2). One kernel per process, lent to every core the host builds. "Do not assume that all kernels will need to be single threaded nor accessed exclusively ... I don't want our design to be unable to take advantage of that."
- **Parts are named in two layers** (Q4). Authors name parts with selectors, which are pure values. Inside a result made from one shape, a part is its ordinal in that shape's fixed enumeration.
- **`self.a.body` is placed** (Q5). Inside the parent it is the child's description under its `at` transform.
- **A body handed down is re-expressed** (Q22). A sub with an `at` sees a body it is given through the inverse of its own `at`.
- **Tolerance is a setting that flows down** (Q6). A purpose's `RepresentationWithin` only checks what was made.
- **Not until probed** (Q7). A kernel result claims no determinism until a probe shows its family repeatable at that engine version.

What stands today (section 8 has the evidence):

- The core gives a kind sections on resources (`Cx::exclusive`), held things released on the resource's thread (`Held`, `Release`), results not hashed by value with a nonce, the debug re-run, trimming by size, and resources that outlive their core while things are held (#11549, #11887).
- Resources belong to a core, are keyed by Rust type, and a second resource of one type panics (`resource.rs::Resources::add`). A section request carries only the resource's `TypeId` (`mailbox.rs::SectionAsk`). Reach between cores is a `ResourceReach`.
- No key holds an engine version (#12077 builds it).
- The instance layer leaves the geometry row of its member-kind table empty (`member_kinds.rs::BUILT`), and its expression adapter refuses geometry, selectors and `self.a.body` (`adapter/unbuilt.rs`, `Unbuilt::SelectorOrGeometry`).
- OCCT can free one shape (#10550). It caches sub-shape ids per parent, so a released child keeps its place in its parent's cache; it leaves a triangulation on a stored shape; it panics in three non-test places; it writes STEP through a temp file it does not always remove; and it states a wrong version constant (section 5.3).
- The code that drives face and edge naming through each operation's history lives in held `engine_build.rs`; Leo released its move (Q24).
- The old engine has no geometry value. A geometry cell holds a `Value::GeometryHandle` whose hash folds the definition's name; placement is applied only when drawing and exporting; queries are passes after the build; the role and provenance names live in one table per build, keyed by kernel handle. Each is a breach the contract's 5.4 lists, and none is carried.

## 3. Scope

In scope:

1. **Program-owned resources** in `crates/reify-eval-core`: a program the host makes, resources added to it once, cores that borrow them. A resource may be a kernel, a solver library or a client of worker subprocesses, and one with child processes ties their lives to reify's. Every resource type is exclusive unless it opts into `Concurrent`. The exclusive case is built; the concurrent case is designed, typed and tested with a toy (Q2, Q18, L10, L11).
2. **The OCCT resource type**: release through `Held`; sub-shapes extracted uncached under fresh ids inside a section and released before it returns (replacing L5; the L-numbers are the labels of the decisions in 7.2); the O16 fixes (L4); panics made errors (L6); the engine version read at run time (L7); STEP written to memory, with no temp file (replacing L8); every kernel error sorted (section 5.3); the per-kernel O11 drop test (#10611 details H.2).
3. **The geometry description value**: pure and hashable; operations, operands, arguments and transforms; no definition name.
4. **Geometry in the instance layer**: the geometry member row, always registered, and a separate kernel slot; placed sub bodies (Q5); bodies handed down (Q22); which members are bodies; a structure value that carries a geometry parameter; one reader request for a call answered by a child kind; the tolerance class flowing down (Q6).
5. **The kept naming and selector code**, called where it lives in `crates/reify-eval` and run inside sections, its kernel bound widened in place; and the six naming-driver functions moved out of held `engine_build.rs` beside it (Q24).
6. **The kernel kinds**: realize (one node per operation that has operands, with cancel), measure (every query the language names), tessellate, select (parts of a shape), export.
7. **The display list and the export set**, made without a kernel, by the old engine's rules.
8. **Selectors and part ordinals** (Q4), with each shape's role and provenance in its own result.
9. **The declared tolerance** of a result that is not deterministic, as a type and a contract sentence.
10. **The repeatability probe** and the kind's comparison method for the debug re-run (Q7, #10611 details G.2).
11. **The long-call measurement** (Q10), which files a decision task, and the look at the first costly kind for #12119.
12. **The end-to-end consumer**: contract Examples 2 and 6, the corpus's `geometry` entries, and the litter-tray bottom deck.
13. **The contract text** of section 6, including every Part C and Part D bullet for Q1 to Q24 of both plans.

Not in scope, with the seam to each in section 9:

- **Meshing with gmsh, the FEA compute kind and loads**: plan 2. Plan 2's volume mesh reads plan 1's `mesh` node; plan 1 makes no volume mesh.
- **Implicit bodies on OpenVDB**, and Fidget: a decision task filed here (Q13). A purpose parameter of kind Field goes to it with Q12.
- **Manifold**: a bookmark filed here (Q3).
- **GD&T conformance, DFM, kinematic and containment passes, `feature()`, `mass_properties`, `split`**: a bookmark filed here, on which the capstone #10552 waits (Q17).
- **An `Output` inside a purpose**: stays unaccepted (Q23).
- **Drawing or exporting the elements of a collection sub**: not done on the old engine and not here (5.8); on #10551's list.
- **Warm starts in trials** (Q8) and **a store that outlives the process** (Q9): plan 2 files both tasks; plan 1's χ lands their contract bullets.
- **Any surface**: the command line, the GUI, the language server, the agent tools, writing a file to disk. The session layer's (#10551).
- **Any file of the old evaluation orchestration**, except the two edits Leo released: β's one arm (Q16) and ε's move (Q24). No leaf changes what the old engine computes (section 12.1, rule 4).

## 4. Who consumes this

`/prd`'s first gate asks that every mechanism name a consumer. Until the switch no surface runs these kinds. The core, instance and solve plans met the same gate, and Leo ruled the basis each time (core plan D1, instance plan D1, solve plan D1). This PRD asks for the same basis (decision D2), with two additions:

1. **Within this PRD every mechanism is consumed by the corpus.** A corpus entry is real `.ri` source, compiled by the real compiler and evaluated by the real kinds on the real core with a real OCCT, its answers compared by path. It runs in the merge gate.
2. **A real design is a consumer no stand-in can satisfy.** Leaf ν evaluates `designs/litter_tray/bottom_deck.ri` on the new core and compares every verdict with the old engine's, which it runs as a `reify check` subprocess. It uses booleans, fillets over selectors, translations, rotations, `union_all`, an `Output` occurrence and a material. `prj/printer_v01/printer.ri` was considered and refused: it does not compile under the instance plan's rules (`docs/notes/instances-sources-that-stop-compiling.md` lists 129 of its lines).
3. **Each mechanism's later consumer is a filed task**: the session layer (#10551), the solve leaves υ (#11859) and φ (#11860), plan 2, and the capstone (#10552), on which this PRD's close leaf becomes a dependency.

| Mechanism | Consumer in this PRD | Later consumer |
|---|---|---|
| Program-owned resources, ids, `Concurrent`, a fallible make, a section reporting a broken resource | the OCCT resource (δ); the toy concurrent resource's tests | plan 2's gmsh worker pool and FEA worker (Q18, Q20); the session layer's one program per process and its store handover (#10551); a second kernel instance, if μ's decision task chooses it |
| The OCCT resource type | every kernel kind (ε to λ) | plan 2 reads its shapes; #10551 |
| The description value; the geometry member row | every corpus entry with geometry | υ and φ; plan 2 (a body to mesh); #10551 |
| The kernel slot | the kernel kinds' registration | plan 2 reads `brep` and `mesh` ids through the instance crate's seam |
| Placed `self.a.body`; a body handed down; which members are bodies | Example 6's union entry; the Bracket entry of Q22; the litter-tray deck | φ (`at auto` placements, #11860) |
| The reader request for a call answered by a child kind | every geometry query | plan 2's compute calls |
| Tolerance class flowing down | tessellate; `RepresentationWithin`; 3MF export | plan 2 (a mesh size floor may read it); #10551 |
| The kept naming code, called in place; the moved naming drivers | realize; select | the old engine, unchanged in behaviour |
| Realize | measure, tessellate, select, export | plan 2's mesher, through `mesh`; φ through measures and selections |
| Measure kinds with declared tolerance | the corpus `geometry` entries; Examples 2 and 6 | υ (#11859); φ (#11860) |
| `DeclaredTolerance` | every measure and selection result | υ; φ; plan 2's compute result |
| The ordinal-set type | selections | plan 2's node sets |
| Tessellate | the display tests; STL and 3MF export | plan 2's volume mesh; the GUI viewport (#10551) |
| Selectors and ordinals; per-shape role and provenance | fillets over selectors in the litter-tray deck; the select entries | plan 2 (load and support targets, Q14); φ |
| Display list; export set | Example 6's display rows; export | the GUI's scene and the bill of materials (#10551) |
| Export | Example 6's STEP read back; the litter-tray STEP | `reify build -o` and the GUI's export (#10551) |
| The kind's comparison method | the debug re-run over the geometry corpus | plan 2's kinds |
| The repeatability probe and its table | the determinism claims of realize, tessellate, measure, export | plan 2's probe of gmsh; #11865 |
| The long-call measurement | — | the decision task it files; #12119 |

## 5. Sketch of approach

### 5.1 Where the code lives

| What | Where | Why there |
|---|---|---|
| Programs, resource ids, `Concurrent`, the comparison method | `crates/reify-eval-core` | They are the core's |
| The description value; selector values over descriptions; `DeclaredTolerance`; the ordinal-set type | `crates/reify-ir` (`value/geometry_description.rs`, `declared_tolerance.rs`, `geometry/ordinal_set.rs`), and one new variant of `Value` | Every crate that holds a value reads them: the evaluator, the instance kinds, the kernel kinds, the solve crate, plan 2's crate |
| The geometry builtins' names (amended, 12.4 β: not their parameter order, which a call's positional arguments already follow) | `crates/reify-builtins` (spine) | `reify-expr` must not depend on `reify-compiler` (`scripts/crate-strata.json`, rule `expr-compiler-independent`); both can depend on `reify-builtins` |
| Building a description from a geometry builtin's call | `crates/reify-expr`, a new module, used only in the instance adapter's mode | It is the evaluator; the old engine never turns the mode on |
| The value-level lowering of an operation | `crates/reify-ir/src/geometry/lowering.rs`, keyed by builtin name | Both engines call it (D8) |
| The kept naming and selector code (`selector_resolve`, `topology_selectors`, `selector_vocabulary_v2`, `topology_attribute_propagation`, `primitive_attribute_seed`, `topology_attribute_resolver`, `kernel_attribute_hook`) | where they live, in `crates/reify-eval`; `reify-eval-geometry` depends on `reify-eval` and calls them | Moving them would flip other tasks' checks and conflict with their branches; plan 2 calls its kept compute functions the same way (its P1). No rule of `scripts/crate-strata.json` forbids a dependency inside the engine stratum (D23) |
| The six naming-driver functions now in held `engine_build.rs` | moved into kept `crates/reify-eval/src/topology_attribute_propagation.rs` (Q24) | Leo released the move; both engines share one copy |
| The geometry member kind; placed and handed-down reads; the reader request; tolerance class; display list; export set; the one corpus runner | `crates/reify-eval-instances` | They need no kernel. The instance crate's library depends on no kernel; its tests dev-depend on the geometry crate (D24) |
| The OCCT resource type and every kernel kind | a new crate, `crates/reify-eval-geometry`, in the `engine` stratum, depending on `reify-eval` | It links OCCT. Plan 2's kinds go beside them or in a sibling crate, as plan 2 decides |
| The O16, L6 and L7 fixes; the uncached extraction; the in-memory STEP writer | `crates/reify-kernel-occt` | It is the kernel. Each change is a new entry point or a change no old-engine answer sees (rule 4) |

**Two rows, not one slot** (D26). The member-kind table's row for `MemberKind::GeometryMember` names the instance crate's geometry member kind, and the instance host always registers it, so a geometry member answers its description on any host. A separate **kernel slot** holds the ids of the kernel kinds: realize (`brep`), tessellate (`mesh`), each query, select and export. Each kind's leaf registers its own id. With the slot empty, a member's `brep` and `mesh` children and every geometry query answer `no-kind-supplied`, naming the kind.

**One corpus runner, in the instance crate** (D24), as the solve plan does it (#11835): `reify-eval-instances` gains a dev-dependency on `reify-eval-geometry` (and later on plan 2's crate), and the runner's geometry host (`tests/corpus_runner/geometry_host.rs`) fills the kernel slot and adds the program's OCCT. Cargo allows a dev-dependency cycle, and `scripts/assert-crate-strata.py` does not count dev-dependencies. If the workspace's feature-union check objects, the leaf escalates, as #11835's PRD (its 15, point 3) says; the fallback that PRD names, a library behind a feature, would red `reify-test-support-is-dev-only` here and is not used. `reify-eval-instances` therefore becomes a crate whose tests touch OCCT: the leaf that adds the dev-dependency (δ) adds it to `scripts/occt-touching-crates.txt`, regenerates the nextest config through `scripts/gen-nextest-config.sh`, and pays the full gate.

**G1 keeps its mechanism.** Scenario G1 and the entry `other/unsupplied-member-kind-fails-others-answered` go on testing "a member whose row is empty answers `no-kind-supplied`, and what reads it is blocked", with the geometry member row emptied in the test's own setup, as the entry's note offers. The entry gains a runner setting that empties the row; its expectations are unchanged (D26).

### 5.2 Program-owned resources (leaf α)

Today a `Core` owns its resources (`host.rs::Core::add_resource`, `resource.rs::Resources`), keyed by `TypeId`; `cx.rs::Cx::exclusive` takes an opaque closure and the request (`mailbox.rs::SectionAsk`) carries only the type; `held.rs::Release::release` takes `&mut R`; and `job.rs` runs a section and a release through `&mut dyn Any`, with every report (`Report::Released` among them) going out on the one channel the resource captured when it was added. Leo ruled that the program owns each kernel and lends it to every core it builds (Q2), and the design session decided that two resources of one type are addressed by an id (L11).

The rules leaf α builds:

1. **A program** owns resources. A core borrows one program, and the program outlives every core built on it. `Builder::build()` with no program makes a private one, and `Core::add_resource` stays as shorthand that adds to it, so existing callers and the test files that add resources do not change.
2. **A resource** is added to a program once, with its id (unique in the program). Its make may fail: a make that fails leaves the resource dead with a new `ResourceDeath` variant naming why (OCCT's version mismatch; plan 2's pool whose worker cannot start), and every section asked of it answers `OutsideFailure::ResourceDead`. A make that succeeds returns the resource with its engine's name and version, read from the library or from a worker's handshake: one source for the version, which #12077's key step reads.
3. **Every resource type is exclusive unless it says otherwise.** `cx.exclusive::<R>` stays unbounded, so every existing call, foreign types such as `Vec<i64>` in the core's tests included, and every pinned trybuild error compile as today. A concurrent type implements `Concurrent` (stating how many sections may run at once, with `R: Sync`), is added through an `R: Concurrent` form, and is asked through `cx.concurrent::<R>`, whose section gets `&R`. Asking `exclusive` of a resource added as concurrent, or the reverse, is a failure naming both, never a panic. `Release` gets a form for a concurrent resource that takes `&R`.
4. **A section request names its resource.** `cx.exclusive::<R>` and `cx.concurrent::<R>` name the type; where the program holds one resource of that type, as in every real case of plans 1 and 2, that is the resource. Where it holds several of one type, the body names which, with an id it got from a held thing (`held.resource()`) or from the host's registration, through an `_on(id, ...)` form. `cx.exclusive::<R>` with several `R` in the program and no `_on` form is a failure naming the ambiguity. The core never chooses.
5. **Only the making resource uses a thing.** A held thing names its program and its resource. A section that reads it through its `Held` on any other resource panics naming both, and that resource is dead, as now.
6. **The program is the reach** in this sense: any core of the program may run a section on any of its resources, so a store handed between cores is readable (L10). No resource reads another's thing. `ResourceReach` and `Core::add_resource_in` are removed, and their tests rewritten.
7. **A release is reported to no core.** *(Amended 2026-12-17 on Leo's ruling R-D, 7.1. As approved on 2026-12-16 this rule sent each release's report to the core whose section made the thing, so that `Core::drain` on that core waited for it.)* A held thing's `ReleaseHome` carries the way back to its resource and that resource's count of the things made in it, and nothing of any core. The per-core count of pending releases (`resource.rs::Resources::pending_releases`) and `Report::Released` are removed. `Core::drain` is removed with them (D28): without its wait on releases it does what `Core::run` does. The moment at which a resource holds exactly the things still held, which a test needs so that it never sleeps, is the program's to give: a call on the program blocks until every thing made in its resources and let go of has been released or, its resource dead, dropped. It is judged on each resource's own count (today `held.rs::ThingsMade`, which counts the things still held and the things not yet released), so it holds whichever core's section made the thing, whichever holder let it go and on whichever thread, and after the core that made it is gone. A core gives a reference to its program, a private one included, so a test that adds its resources through `Core::add_resource` reaches the call. A test calls `run` first, so that a product no body waits for has been delivered and dropped. While another thread is still letting things go, the call promises only that it was so at a moment during the call. Nothing the core does waits on it.
8. **A section can report a broken resource.** `Section` gains a call that marks its resource dead with a reason, without panicking; the section's node then ends with the existing passing failure `OutsideFailure::ResourceDead`. A kernel kind uses it for an error that means the kernel's own state is broken (5.3).
9. **A section can hand its cancel flag to a kernel.** `Section` gains a cloneable view of its cancel flag, so a kernel's own cancel latch (OCCT's `OpControl`) can be tied to it.
10. **Dropping.** A core may be dropped while the program lives; its results keep their held things. When the program is dropped, each resource stays on its threads until every thing made in it is released, then is dropped there. The process-wide count of #11887 counts resources waiting past their program.
11. **A resource is not only a kernel.** It is anything sections use one at a time or up to N at once: a kernel, a solver library, a client of worker subprocesses. Plan 2's gmsh worker pool and FEA worker are of the last kind (Q18), possibly with several children at once.
12. **A resource with child processes ties each child's life to reify's.** A child process is an effect outside the process (contract 5.5). The GUI ends through `process::exit`, which runs no destructor. So such a resource type makes each child end when reify ends, however it ends. How is the resource type's (plan 2's for gmsh and FEA); α states the duty (E2).

The concurrent case has no real user in plan 1. It is tested with a toy resource that counts how many of its sections are in flight (scenario K5). Its first real user is plan 2's worker pool.

### 5.3 The OCCT resource type (leaf δ)

The resource type wraps `OcctKernel` (`crates/reify-kernel-occt/src/lib.rs`), which is `!Send` and is made on the resource's own thread, so the resource thread replaces the actor thread of `OcctKernelHandle`. It is exclusive. The old engine keeps `OcctKernelHandle` unchanged.

| Duty | How |
|---|---|
| Release (O10, O11) | A held thing is `OcctShape(GeometryHandleId)`, an id into the kernel's table, never a pointer. `Release` calls `OcctKernel::release`. The resource keeps only its own table |
| Sub-shapes (replaces L5 and an earlier by-ordinal entry point; #10611 H.5) | A new entry point extracts a shape's faces, edges or vertices **uncached, under fresh ids**: each is a real store entry, with its parent link kept (so `OwnerBody` and `ShapeStore::parent_of` work) and its ordinal in the parent's `TopExp::MapShapes` enumeration recorded beside the link, but no entry in the parent's extraction cache. The kept code then runs unchanged against real store handles, and OCCT answers every query it issues on a sub-shape (`FaceNormal`, `EdgeLength`, `Centroid`, `AdjacentFaces`, `AncestorFacesOfEdge` and the rest) through `store.get(id)`, as today. The section releases every fresh id before it returns (O16). No sub-shape id leaves a section, so two results never wrap one id (H.5). `ShapeStore::sub_shapes` and its cache are unchanged and unused by the new kinds |
| What leans on the parent's cache | `ShapeStore::indices_of`, which maps selected sub-shape ids to positions, does: it looks the ids up in the parent's cached extraction (`ShapeStore::sub_shapes`). OCCT's own operations call it with the ids an operation is given: a fillet's, chamfer's or draft's selected edges or faces (`execute.rs`) and the history decode (`history.rs`). So `indices_of` first reads a fresh id's recorded ordinal, then falls back to the cache as today. An old-engine call never meets a fresh id, so its answers do not change. Ordinals at the section's edge come from the same `indices_of` |
| O16, tessellation (L4) | `cpp/occt_wrapper.cpp::mesh_shape_once` leaves its triangulation on the stored shape. A new entry point tessellates a copy. `OcctKernel::tessellate`, which the old engine calls, is unchanged, and so is the test that pins its behaviour (`gtransform_tessellation_ordering_integration.rs::transforming_a_tessellated_source_leaves_the_sources_own_mesh_intact`). The volume fallback `mesh_based_volume` (reached from `volume_measurement` when the exact volume is zero) also triangulates the stored shape: a measure section reaches it only through the copy |
| O16, STEP schema (L4) | The STEP writer's `write.step.schema` static is left at the last value. The section restores it on every exit |
| O17, panics (L6) | `step_document.rs` has an `unreachable!` and an `expect` outside tests, `topological_weld.rs` two `expect`s. Each becomes an error |
| Engine version (L7) | A new FFI returns `OCC_VERSION_COMPLETE` from the headers OCCT was compiled against (`"7.8.1"` in `/usr/include/opencascade/Standard_Version.hxx` on this host). The resource's make returns it, after checking its major and minor against `occt_soname()`, which `build.rs` records from the linked library. A mismatch, or `occt_soname()` answering `None`, makes the make fail with the new `ResourceDeath` variant, naming the cause. `register.rs::OCCT_KERNEL_VERSION` ("7.9.3", wrong) is corrected to the same reading |
| STEP, written to memory (replaces L8) | OCCT 7.8.1 has `STEPControl_Writer::WriteStream(std::ostream&)` (`/usr/include/opencascade/STEPControl_Writer.hxx`). The new export entry point writes STEP to an in-memory stream: it makes no temp file, so the effect outside the process that `cpp/step_io.cpp`'s `/tmp/reify_step_XXXXXX` has today does not arise on the new path, and neither does `ExportError::IoError` |
| The clock (O1, O14) | OCCT's STEP writer stamps the time of day into the header. The new export entry point sets a fixed timestamp (D14) |
| One per process | The resource type refuses a second live instance in a process (D13): its make fails. The source is reify's own wrapper doc, the header of `crates/reify-kernel-occt/src/handle.rs`. Each test binary makes one program, and its tests share it; the O11 test, which drops its program, is a test binary of its own (12.1, rule 12) |
| Off-thread use (L9, #10611 I.6) | A `Held` wraps an id, so a body cannot reach into OCCT through it without an engine call. A finding; no new sentence |
| Test isolation and the gate | `reify-eval-geometry` depends on `reify-kernel-occt`, so δ adds it, and `reify-eval-instances` for its dev-dependency, to `scripts/occt-touching-crates.txt`, and regenerates the nextest config (`scripts/gen-nextest-config.sh`, `.config/nextest.toml`), or `tests/infra/test_occt_gated_scope.sh` reds. These are verify-pipeline paths, so δ pays the full gate |

**Kernel errors, sorted.** Every variant of `GeometryError`, `QueryError`, `TessError` and `ExportError` (`crates/reify-ir/src/geometry/error.rs`), and of the `KernelFault` three of them carry, is one of three things:

| Variant | Is | So |
|---|---|---|
| `GeometryError::{OperationFailed, MeshContractViolation, TopologyBuildFailed}`; `QueryError::{QueryFailed, NonFiniteParameter}`; `TessError::TessellationFailed`; `ExportError::FormatError`; `KernelFault::{ContractViolation, KernelFailure}` wherever it is carried | (a) an outcome that follows from the inputs | a stored failure with a code; its description holds no kernel id (an ordinal where it names a part) |
| `GeometryError::Cancelled` | (b) returned in place of an outcome | nothing is stored (O13); the run is given up |
| a `KernelFailure` caused by `std::bad_alloc`, which `wrap_occt_call` files under the catch-all `Internal` kind, or by OCCT's `Standard_OutOfMemory`, which it files under `Native` through its `Standard_Failure` arm (`cpp/occt_common.h`, `ffi_fault.rs::FfiFaultKind`) | (b) out of memory | returned as the existing `OutsideFailure::OutOfMemory`. δ tells both apart where they land, kept code |
| `GeometryError::{InvalidReference, CorruptHandle, InitFailed}`; `QueryError::InvalidHandle`; `TessError::InvalidHandle`; `ExportError::InvalidHandle`; `KernelFault::CorruptHandle` | (c) a sign the kernel's state is broken: a `Held`, and a section's own fresh ids, make a missing or corrupt handle impossible | the section reports its resource broken (5.2 rule 8); the resource is dead, the existing passing failure. No panic |
| `ExportError::IoError` | does not arise | the new export path writes to memory |

The O11 test (#10611 details H.2), in a test binary of its own: make things through every path of OCCT that caches or shares (primitives, booleans, the uncached extraction twice, tessellation, STEP export and import), let go of every answer, drop every core and then the program, and see the kernel dropped before the drop returns, on its own thread. A ring between two resources cannot be caught by one resource's test; the blanket rule O11 makes it impossible by review. Plan 2's resources repeat the test.

### 5.4 The geometry description value (leaf β)

A description is a tree. Each node is an operation of the language's geometry vocabulary (a primitive, a boolean, a transform, a modifier, a pattern, a sweep, a profile), its arguments as evaluated values in a canonical order, and its operands as descriptions. Two more node forms: **placed**, a transform applied to a description (5.5); and **selector**, a query over a description (5.7). A description holds no definition name, no path, no source position and no kernel number. Its content is a hash of the tree, computed once when the node is built and kept with it.

It is a new variant, `Value::Geometry`, of `reify_ir::Value`, so ordinary evaluation carries it (D1). Adding it needs one arm in the held `crates/reify-eval/src/lib.rs::value_type_kind_matches`; Leo released β for that arm and nothing else (Q16). The kept exhaustive matches gain an arm too: `crates/reify-eval/src/realized_world.rs` (not held), `reify-ir`'s `compare.rs`, `display.rs`, `value_deep.rs` and `value/value_type/tests.rs`.

The evaluator builds a description when the instance adapter's mode is on and it meets a call of a geometry builtin. A geometry builtin's call compiles to a positional `FunctionCall` typed as a dimensionless scalar, and `union` and `difference` name both a solid boolean and a selector composition. So the names move to `crates/reify-builtins`, where both `reify-compiler` and `reify-expr` can read them, and the evaluator chooses the description by the call's compiled result type. (Amended, 12.4 β: the parameter order does not move. A description's arguments are in the call's positional order, which is the builtin's parameter order.) The old engine never turns the mode on, so it still mints its symbolic handles (`reify-expr/src/lib.rs::insert_symbolic_geometry_member`).

### 5.5 Geometry in the instance layer (leaf γ)

- **The geometry member kind.** It evaluates the member's unit as a cell does; its result, the description, declares two children, `brep` (realize) and `mesh` (tessellate), with the ids the kernel slot gives. The instance host always registers it (5.1).
- **One reader request for a call answered by a child kind.** `volume(body)`, `distance(a, b)`, a selector's resolution, and later plan 2's compute calls: the evaluator asks its reader with one new request of `reify-expr/src/reader.rs::PendingReader`, as it asks to open a value (`PendingReader::open`). The request carries the call's name and its evaluated arguments. The adapter (`adapter/reader.rs`) declares a child at that call site, of the kind the slot names for the call, with the arguments as constant bindings, and the cell waits. A child is declared only when every argument is answered and defined; otherwise the call is undefined with its arguments' class. The rule is the same for geometry and compute calls. Plan 2 adds its compute calls on the same request; it adds no second hook.
- **What a call does with a missing kind.** The call's operands are read first. A member that answers a failure blocks the call, as scenario G1 expects. Only a call whose operands are all read and defined, and whose kind the slot does not name, answers `no-kind-supplied` naming the query.
- **Placed reads (Q5).** `self.a.body` inside the parent reads `a`'s geometry member and `a`'s placement cell (`/at[a]`, built by `at_cells.rs`), and is the placed node of the two. A sub with no `at` reads its description unchanged. The comment on form (g) of `crates/reify-syntax/tests/fixtures/sub_placement_spec_example.ri` says that on the new engine `self.bolt.body` is already placed; the fixture is parse-only.
- **A body handed down (Q22).** A geometry argument given to a sub with an `at` (`sub b : Bracket { mate = self.plate.body } at T`) is the placed node of the argument under the inverse of the sub's `at`, so a body is always expressed in the frame of the instance that reads it. A made instance (a constructor call) has the identity. Under `at auto` the inverse reads the unknown, so the argument depends on it (φ's seam). Cost, as told to Leo: moving the sub changes what it was given, so its shapes are made again.
- **Which members are bodies** (the design session's rule, told to Leo). A body is drawn and exported where it is made: a geometry member is a body when its description's root operation is made in this instance. A bare read is not a body: of a parameter given by argument (Q22, or an `Output`'s `subject`), of another instance's body (`let g = self.a.body`), or of another member (`let b = a`); and neither is a parameter defaulted to one (`param b : Solid = a`). The old compiler agrees: it emits no realization for `LetKind::CrossSubGeometryAlias` and lowers a parameter's default only when it is a geometry call (`crates/reify-compiler/src/entity.rs`). A parameter whose default is a geometry call is a body of its instance, as the litter-tray deck's `param geometry : Solid = difference(...)` is.
- **A structure value carries a geometry parameter** as its description, in the frame of the instance that made the value. `as-value` stops answering `no-kind-supplied` for it.
- **The tolerance class (Q6).** Each instance is given its class as a binding. A definition whose body writes `#precision(<length>)` sets it for its instances and every instance below; otherwise an instance takes its parent's; a root takes its module's `#precision`, and the default is the old engine's 0.1 mm (`Engine::DEFAULT_TESSELLATION_TOLERANCE`, which `module_pragmas.rs` documents as 0.0001 m). A made instance takes the class of the instance whose text makes it; an opened value is evaluated where it is opened and takes that place's class. The second output reads no pragma today (`reify-eval-source/src/module_context.rs` reads only `no_prelude`), so γ carries `#precision` in the second output. Only kinds that read the class are keyed by it. A class is the written length, compared exactly.
- **A geometry `let` inside a purpose's body** is a cell of the purpose instance, evaluated like any other (D11).

### 5.6 The kinds

| Kind | Declared by, at | Reads | Result | Content | Size | Determinism | Sections |
|---|---|---|---|---|---|---|---|
| geometry member | its instance, at the member's step | its unit, like a cell | a description; declares `brep` and `mesh` | by value | the tree's bytes | deterministic | none |
| realize | `<member>/brep`; a call site; another realize node for an operand that has operands | its description | a held B-rep shape, its per-face record (5.7), and a fingerprint (5.10) | not hashed by value: key and nonce | an estimate from the shape's face, edge and vertex counts | claims nothing until its family is probed (5.10) | one: makes this node's operation from its operands' held shapes under an `OpControl` tied to the section's cancel and progress; releases what it made and does not keep, every fresh sub-shape id included |
| measure (one per query) | a call site | the realize result of each operand | a value, with its `DeclaredTolerance` | by value | the value's bytes | claims nothing until probed | one |
| tessellate | `<member>/mesh`; a call site; export | the realize result; a tolerance | a `TessellatedBody` (`reify-ir/src/geometry/boundary_topology.rs`): the welded mesh and its `BoundaryTopology`, the type meshing-service α (#8284) already produces | by value | the arrays' bytes | claims nothing until probed | one, on a copy of the shape (L4) |
| select | a call site; an operation that takes a selector does it inside its own section | the realize result; the selector | an ordinal set of one shape, with its `DeclaredTolerance` where a coordinate or predicate decided it | by value | small | claims nothing until probed | one |
| display list | each instance, a fixed child | its own members' kinds and marks; each sub's placement cell | a list: each body by step with its `aux` mark, each non-collection sub by step with its transform and mark | by value | small | deterministic | none |
| export set | each instance, a fixed child | its own bodies and their order; each non-collection sub's export set and placement cell | the bodies to export below this instance, placed in its frame | by value | descriptions only | deterministic | none |
| export | each `STEPOutput`, `STLOutput` and `ThreeMFOutput` instance, a fixed child; a root the session names (#10551) | the occurrence's `subject`, or the root's export set; the occurrence's parameters | the file's bytes | by value | the bytes | claims nothing until probed | one per format; STL and 3MF declare a tessellate child at their tolerance |

Every kernel call runs inside a section on the OCCT resource (L3, R-A). A body reads everything it needs, then runs its section; nothing heavy runs in a body, so the one-cheap-look rule protects all of it. A kernel error is sorted as 5.3 says (O13, Q11).

**Realize is one node per operation that has operands** (D4). An operand that has operands is a child realize node; a primitive is made in its consumer's section. Equal descriptions anywhere share one shape, so two pegs with equal `w` share their member's `brep`; an edit re-makes only the operations above it. A placed node is its own operation: in Example 6 the placed node of `self.b.body` makes the box itself in its section and transforms it, and OCCT's transform copies the shape (`BRepBuilderAPI_Transform` with copy set true, `occt_wrapper.cpp`). So a placed body shares no kernel shape with the unplaced member.

**Cancel.** OCCT polls an `OpControl` cancel latch inside boolean builds and publishes progress (`OcctKernel::execute_with_history_controlled`). Realize uses the controlled call with a control tied to the section's cancel flag (5.2 rule 9) and its progress. A cancelled operation is returned in place of an outcome, and nothing is stored. Calls that do not poll still run to their end. This answers #10611 question 8 for geometry.

**Under a view** (a solve's trial), every kind runs cold: `previous` gives nothing (contract 5.7, Q8).

### 5.7 Parts of a shape (leaf θ, with ε)

Two layers, as Leo ruled (Q4):

- **Selectors** are values: a description node over its operand. Leaf forms: a label (below); a role (persistent naming v2's role vocabulary, `reify_ir::geometry_id::Role`); the operation that made the part, named by its position in the shape's description (a list of operand indices from the root); a geometric predicate (`faces_by_normal`, `edges_parallel_to`, `edges_at_height` and the rest of `GEOMETRY_TOPOLOGY_SELECTOR_NAMES`); a coordinate. Union, intersection and difference compose them, by the rule of `docs/prds/v0_6/selector-resolution-factoring.md`. A selector holds no kernel number.
- **Ordinals.** Inside a result made from one shape (a selection, a mesh's per-triangle face record, plan 2's node sets), a part is its position in the shape's canonical enumeration. **There is one enumeration**: the `TopExp::MapShapes` order that `ShapeStore::indices_of` gives, that `OcctKernelHandle::tessellate_with_topology` already uses, and that `TessellatedBody` records (its module header: "Ordinals are `TopExp::MapShapes` positions (0-based) for faces, edges, vertices and solids"; meshing-service α, #8284). Plan 1's selections, per-face records and meshes, and plan 2's node sets, all use it. The ordinal-set type lives in `reify-ir`, so plan 2 reads it without naming an OCCT crate. An ordinal is valid only where the result's key holds that shape's content.

**The kept code runs inside the section, where it lives** (D23). About 8.8k lines of kept code compute roles and provenance and resolve selectors today: `selector_resolve.rs`, `topology_attribute_propagation.rs`, `primitive_attribute_seed.rs`, `topology_attribute_resolver.rs`, with `topology_selectors.rs`, `selector_vocabulary_v2.rs` and `kernel_attribute_hook.rs` beside them, all in `crates/reify-eval/src`. They take a `TopologyAttributeTable` and a kernel as parameters, keep no engine state, and none of them is held. `reify-eval-geometry` depends on `reify-eval` and calls them where they live.

**The naming drivers move out of held `engine_build.rs`** (Q24). What drives naming through each operation's history lives only in held `crates/reify-eval/src/engine_build.rs`: `populate_attribute_history`, `populate_local_feature_op`, `populate_single_parent_sweep_op`, `populate_loft_op`, `populate_boolean_op` and `parent_handles_for_op`, about 700 lines. Leaf ε, released by name, moves them into kept `topology_attribute_propagation.rs`, beside the helpers they call, with the private items only they use: the `ParentHandles` enum and its `impl`, `build_cap_vertex_index_lists` and `try_extract_sweep_cap_vertex_data`. `TopologyCorrespondenceDropTally` stays, since only the build loop uses it, and `record_solid_attribute` is already in kept `primitive_attribute_seed.rs`. `engine_build.rs` imports and calls them; its tests in `engine_build/tests.rs` and `engine_build/populate_local_feature_tests.rs` reach them through that import, unedited. No behaviour changes, and both engines share one copy. The move stays in ε, not a leaf of its own, because Q24 releases "plan 1's make-a-shape leaf" by name.

**The kernel bound widens in place.** Each kept function's kernel parameter (`&mut dyn GeometryKernel` or `K: GeometryKernel`) becomes a generic `<K: SectionKernel + ?Sized>`, where `SectionKernel` is a narrow trait in `crates/reify-ir/src/geometry/kernel.rs` with a blanket impl for every `GeometryKernel`, `dyn GeometryKernel` included, so held `engine_build.rs`, which passes `&mut dyn GeometryKernel`, and every other caller compile unchanged. Its methods are the calls the kept code makes: `extract_faces`, `extract_edges` and `extract_vertices`, which the blanket impl answers through `reify_ir::kernel_calls` with today's error for a kernel without the capability; `query`; `query_many`; and `tessellate`, which `topology_selectors.rs` calls in production for per-vertex normals. It has no `Send + Sync`, which a `!Send` `OcctKernel` could not meet. ε widens `seed_primitive_attributes`, `seed_primitive_attributes_for_handle`, the moved drivers and `kernel_calls::extract_*`; θ widens `selector_resolve::resolve`, `resolve_with_attributes` and the generic selector functions of `topology_selectors.rs` and `selector_vocabulary_v2.rs` they call. The trait is defined over what the kernel-interface plan leaves (section 9): its `query` returns whatever `GeometryKernel::query` returns, and its other bodies go through `kernel_calls`, the call surface that plan keeps.

**The section view.** Inside a realize or select section, the section view implements `SectionKernel` over the `&mut OcctKernel`: an extraction goes through the uncached entry point (5.3), giving real store handles under fresh ids; `query` and `query_many` go to the kernel unchanged; `tessellate` goes through the copy entry point (L4). A fresh `TopologyAttributeTable` lives for the section only, so the table is per body, not per build. The view seeds it from the operands' per-face records (ordinals mapped to the fresh ids of this section), the kept code seeds and propagates it through the operation's history (`execute_with_history_controlled` gives the history by sub-shape index), and at the section's edge the view translates back: handles to ordinals through `indices_of`, and each `FeatureId` (`FeatureId::Realization(RealizationNodeId)`, which holds a definition name, as `ModEntry.splitting_feature_id` does) to the operation's position in the description. The view mints those feature ids itself, one per position, so no definition name ever enters. It then releases every fresh id. The record kept in the realize result is per face by ordinal: role, local index, modification history and provenance by position.

**Labels, with the meaning main has at θ's commit.** 80 tracked `.ri` files name FEA targets by a string (`face(x, "root")`, `vertex(_, "tip")`, `face(_, "x_min")`; counted with `git grep -l -E '\b(face|edge|vertex)\([^,()]+, *"'`). Today only the FEA reads such a label as a name, on the synthetic box form of the call: `root` is the clamp it applies (`elastic_static.rs`, `SYNTHETIC_CLAMP_FACE`) and `x_min` to `z_max` the six faces of that box (`elastic_static.rs::BOX_FACES`). On a body, a role keyword (`top`, `bottom`, `start`, `end`, `side`) resolves by role through `geometry_ops.rs::cap_kind_translation`, the path #4829's text says it keeps; any other label resolves to an empty selection with the warning `TopologyTagStale` (`selector_resolve.rs::resolve`, its `LeafQuery::Named` arm). The ad-hoc forms `@face("top")` and `@edge(...)` (5 tracked files, some in comments; `git grep -l -E '@(face|edge|vertex)\b'`) take the same role path. θ carries the label leaf and the ad-hoc forms with that meaning; no primitive attaches a label (D21 was cut, told to Leo). Task #4829 (pending, every dependency done) removes the user-string `Named` semantics and keeps the role-keyword path; θ depends on it, so θ builds on its result (section 9).

**`split`** (a solid into a list of solids) has one tracked user, a compiler smoke fixture (`crates/reify-compiler/tests/fixtures/stdlib_geometry_ops_smoke.ri`). It answers "not built yet" naming the bookmark of section 11.

**An operation that takes a selector** (a fillet over `edges_parallel_to(blank, up, 1deg)`) resolves it inside its own section against its operand's held shape. No selection leaves the section.

### 5.8 The display list and the export set (leaf ι)

Two sets, carrying the old engine's rules exactly, over the bodies of 5.5:

- **The display list** of an instance lists every body by step, and each sub by step with its transform. An `aux let` or `aux` sub is listed, marked hidden: it is tessellated and shipped hidden, not left out (`docs/prds/v0_6/sub-placement-and-surfacing.md` §3, rule 2). The old engine's other exclusion, `is_query_only` (`geometry_ops.rs::surface_subtree`), marks only the old compiler's hoisted `__geoq_<N>` inline query arguments, which do not exist on the new engine; it has no counterpart here.
- **The export set** of an instance holds its final body, picked as the old engine picks it (`geometry_ops.rs::non_final_realization_indices`, the fix for esc-3905-277, a STEP with three overlapping solids): the last body in declaration order among all its bodies, `aux` ones included; then dropped if it is `aux`. Each non-`aux` sub contributes its own export set, placed by its `at`.
- **Collections**: the old engine neither draws nor exports the elements of a collection sub (`walk_placed_realizations`: `if sub.is_collection { continue; }`; `sub-placement-and-surfacing.md` §10 leaves per-element placement out). The instance plan's rule ("Only places are enumerated for drawing, export, mass and the bill of materials", `docs/instance-kinds-design.md`) restricts what may be listed and does not require every place to be, so the old rule is carried: a collection sub contributes nothing to either set. It goes on #10551's list as a known gap the switch keeps.
- **A lift is not a body.** `let lifted = self.leaf.body` is a bare read of another instance's body, so it is neither drawn nor exported, and a parent's lift no longer coincides with the child's own body. That answers #6593's question on the new engine (section 11).
- Only places are listed (L12): a structure value is never a body.

Moving a child changes its parent's display list and starts no section for the list. What reads the moved child's placed body (a measure, a parent's union) is made again, because its placed description changed; the child's own `brep` and `mesh` are found.

### 5.9 Export (leaf λ)

The old engine's users export: `reify build -o file.step|stl|3mf` and the GUI. So the switch needs it. An export kind's result is the file's bytes. It never writes a file: a body may run any number of times (O14), and writing is the session layer's.

- **What is exported.** Each `STEPOutput`, `STLOutput` and `ThreeMFOutput` occurrence exports its `subject`. A root the session names exports its export set (5.8).
- **STEP** is one section that builds a compound of the shapes and writes it to memory through `WriteStream`, with a fixed header timestamp.
- **STL** tessellates at `STLOutput.resolution`, always (its default is 0.1 mm, `crates/reify-compiler/stdlib/io.ri`). **3MF** tessellates at the instance's tolerance class. Each export declares its own tessellate child at that tolerance.
- **Every parameter of the four `Output` definitions** in `crates/reify-compiler/stdlib/io.ri` is honoured or declared ignored with an owning task (INV-PD-1): `format`, `version` (the STEP schema), `resolution` (STL), `include_materials` and `include_colors` (3MF), `pane` and `style` (`DisplayOutput`), and `path`, which is the session layer's (#10551).

### 5.10 Repeatability, and the comparison method (leaves κ₁, κ₂)

**The comparison method (κ₁).** The core's debug re-run samples only runs that claimed deterministic (`rerun.rs`), and compares a result not hashed by value by its requests alone (`Counters::reruns_not_compared_by_bits`). #11889 lands first and adds a kind's judgement of tolerance for its own sampled check; κ₁ extends it into one method, `compare(a, b)`, whose answer is: identical; within tolerance; differs; or cannot compare (D16). The realize kind compares the fingerprints its sections record: a hash of OCCT's own serialization of the shape. The re-run uses `compare`; the counter then counts only kinds that cannot compare.

**The probe (κ₂).** For each family of OCCT operations (primitives, booleans, fillets and chamfers, transforms, sweeps and lofts, tessellation, each query, STEP export), a test makes the same small set of shapes twice in two fresh processes, in both orders, and compares the bits. The table of families that passed has one home: a data file compiled into `reify-eval-geometry`, with the OCCT version it passed at; the committed note cites it and does not copy it. A kind claims deterministic only where every operation its section ran is of a passed family at the version the resource reports. A gate check fails when the table's version differs from the loaded OCCT's, so an upgrade is loud. Only once κ₂ lands do realize's results claim anything, so only then does the re-run sample them; scenario C4 is κ₂'s.

### 5.11 Purpose checks (leaf η)

`RepresentationWithin(subject, bound)` only checks the shape that was made (Q6). Its call site declares a measure of the deviation between the subject's B-rep and its mesh at the instance's tolerance class (`OcctKernel::measure_mesh_deviation`). Where the deviation exceeds the bound, the verdict is violated, and its description names the setting to change by ref (the `#precision` that set the class, or the module default), the position attached when shown (contract 5.4).

### 5.12 Measures and the declared tolerance (leaves ζ₁, ζ₂)

The language names these geometry queries (`builtin_families.rs::GEOMETRY_QUERY_NAMES` and the selector family). Tracked `.ri` files that call each, counted on 2026-12-16 with `git grep -l`, are a rough weight, since some names also have non-geometry forms.

| Query | Files | Carried by |
|---|---|---|
| `volume` | 44 | ζ₁ |
| `area`, `centroid`, `bounding_box` | 5, 7, 7 | ζ₁ |
| `distance` | 8 | ζ₁ |
| `center_of_mass`, `moment_of_inertia` (with a density) | 4, 8 | ζ₁ |
| `RepresentationWithin` | 21 files name it | η |
| `length`, `perimeter`, `contains`, `intersects`, `geo_equiv`, `angle`, `curvature`, `normal`, `max_deviation`, `closest_point`, `is_on`, `angle_between_surfaces` | 7, 3, 7, 5, 3, 10, 4, 7, 4, and the last three not counted | ζ₂ |
| the selector family (`faces_by_normal`, `edges_parallel_to`, `edges_at_height`, `adjacent_faces`, `shared_edges` and the rest) | 33, 14, 12, 6, 8 among them | θ |
| `feature()`, `mass_properties`, `split` | 1, 1, 1 | the bookmark of section 11 |

**`DeclaredTolerance`** is plan 1's type, built by ζ₁ in `crates/reify-ir/src/declared_tolerance.rs` (D25). It is structured: a scalar measure declares one bound, a dimensioned scalar; a datum (an axis, a plane, a point, a frame) declares one per component kind; plan 2's compute result declares one per declared field of its result type, keyed by that field's declaration and never by a string naming a quantity. A measure or selection result carries it. The bound is the kind's own, stated per query and tested: across the probe's runs and across a chain of edits, a measured value stays within it of a cold one. A realized shape declares none: a solve reads a shape only through a measure or a selection. Carrying a tolerance through an expression that reads a measured value is the solve's (#11859, #11860). The contract sentence is E7, which ζ₁ writes.

A query on a representation that cannot answer it is a coded failure, never a value (kernel-geometry-queries §5.4's rule, carried).

### 5.13 The long call, and one cheap look (leaf μ)

Some kernel calls can be interrupted: OCCT's booleans poll a cancel latch (5.6). The rest delay urgent work on the same resource by their own length. Leo ruled: measure first, on a real design on the new core, then decide (Q10). Leaf μ loads `designs/litter_tray/top_deck.ri` (its sieve is a boolean of thousands of cylinders; on the old engine the cut took about two minutes at 4,590 holes, task #5317) and measures, with the core's counters and the host's event times: how long an urgent section (a slider tick's re-realize and tessellate) waits behind a running background section (the deck's export), across the deck's sizes, and how long a cancel of the background boolean takes to free the resource. It commits the numbers and files a decision task with the remedies: hold background kernel work while a slider is held; cancel the background call and run it again later; a second OCCT (with D13's fact that one process holds one OCCT, which goes to Leo in that task); a concurrent kernel. Nothing is built before the measurement.

The same run gives the look the one-cheap-look plan owes task #12119 at the first costly kind (L3): how many sections the Drop rule starts for branches a reader is about to leave, against a fresh evaluation. It is a note on #12119.

### 5.14 The corpus and the real design

Corpus words: `geometry-value` (γ), `display` (ι), `geometry` (ζ₁; the word the waiting entries already need), `geometry-query` (ζ₂), `mesh` (η), `selector` (θ) and `export` (λ). All run in the one runner (5.1). Each word's leaf touches `crates/reify-eval-instances/tests/corpus_runner/needs.rs` (a `Need` row with its owner; plan 1 gains an owning plan in `corpus_runner/plan.rs`, as the solve plan's `Plan::Solve` did), `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`, and the runner's geometry host, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`. γ, ι, ζ₁, ζ₂, η, θ and λ serialise on those shared files, as the solve plan's leaves do (its 12.3).

Four entries wait on `geometry` today (`waiting.toml`, row `10611 = 4`):

- `waiting-on-geometry/constraint-verdicts-including-geometry-measure`: passes at ζ₁.
- `waiting-on-geometry/purpose-evaluates-geometry-queries`: passes at ζ₁, its open rows answered per D11.
- `waiting-on-geometry/purpose-conforms-is-measured-not-scalar`: ζ₁ adds to its needs line the word of the bookmark of section 11, and the bookmark's `Need` row; its expected answer is not edited (D12).
- `solve-not-built/nondeterministic-result-duty-away-from-the-edge`: also needs υ's word `result-in-solve`, so it waits for υ.

The entry `counting-constraint-that-fails-blocks-the-solve` uses a geometry member as a member that fails; it gets the same runner setting as the unsupplied entry (the geometry member row emptied), until solve leaf υ moves it onto a stand-in kind that fails, as its note says.

## 6. Proposed contract edits

Each is **PROPOSED** and goes to Leo with this plan. Leaf χ writes E1, E3, E5, E6 and E8 once he approves them; leaf α writes E2, leaf κ₁ writes E4 and leaf ζ₁ writes E7, each in its own change, because each describes code that leaf builds. E6 holds every Part C and Part D bullet for Q1 to Q24 of both plans. Plan 2 lands only its own two edits: FE1 (Example 7's body form) and FE2 (section 9's new passing fault, Q20). A leaf that must depart from the approved wording escalates. Each change to Part A gets a marker at the text, a bullet in Part C and a row in the amendment log. The log's header covers Part A only; the rows offered for Part B, C and D changes are for Leo to keep or drop.

**E1. Section 5.4, Q4.** After the bullet "**Parts of a shape.** ...", add:

> - **A part inside a result made from one shape.** Inside a result made from one shape, such as a mesh's record of which face each node lies on, a set of measured faces or a load's node set, a part may be named by its ordinal in that shape's own fixed enumeration of its faces, edges or vertices. A kernel has one such enumeration, and every result made from one shape uses it (for OCCT, the `TopExp::MapShapes` order). The ordinal is valid only where the result's key holds that shape's content. Authors name parts with selectors, which are values: a role, the operation that made the part by its position in the shape's description, a geometric predicate, a coordinate. A number a kernel handed out lives only inside a held thing, or inside the section that made it. *(Leo's ruling Q4 of 2026-12-16, esc-10611-1; Part C.)*

Log row: `| <date> | 5.4 | Added the bullet "A part inside a result made from one shape" after "Parts of a shape". Nothing was removed | Leo's ruling Q4 of 2026-12-16 (esc-10611-1, Part C) | leaf χ |`

**E2. Sections 2.2 (O11), 2.3, 2.4, 5.5 and 10; Q2, Q18, L10, L11.** The text says "resource" throughout, never "kernel" where a resource is meant. Replacing the ruled reach sentence (esc-10571-3, Q4, built by #11548) follows from Q2 and is this plan's proposal for Leo to approve; the replacement itself is not his ruling.

- 2.3, the comment on `exclusive` ("Run a synchronous section that asks nothing of the core, with exclusive use of a resource: a kernel, a solver library, a worker thread. Waits for the resource.") becomes "Run a synchronous section that asks nothing of the core, with exclusive use of a resource: a kernel, a solver library, a client of worker processes. Waits for the resource." After the `exclusive` line, add:

  ```
      // Run a synchronous section on a resource whose type is `Concurrent`: up to the number
      // it declares run at once, each with shared use of it. The same small handle.
      async fn concurrent<R: Concurrent, T>(&self, f: impl FnOnce(&R, &Section) -> T) -> T;
  ```

  and after the block: "A resource is anything a section uses one thread at a time, or up to a stated number at once: a kernel, a solver library, a client of worker processes. Every resource type is exclusive unless it is declared `Concurrent`; asking a resource the other way is a failure naming both. A body names the resource a section runs on: by its type, where the program holds one resource of that type, and otherwise by its id; asking by type where there are several is a failure. A section can tell its resource that the resource's own state is broken; the resource is then dead, as after a panic. The author of a concurrent resource type owes that its sections may run at once with shared use of it; the core cannot check this."
- 2.4, add to the code block: "`program.add_resource(id, make) // once per resource, for the process; make returns the resource and its engine's name and version, or fails`" and "`program.core(...) -> a core that borrows the program's resources`", and after it: "A host makes one program per process. Every core it builds borrows the program's resources, so a store handed from one core to another holds things the other can read. A resource whose make fails is dead, and says why."
- 5.5, replace the passage from "A thing held inside a resource names the core whose resource made it." to "a resource added alone reaches only what it made." with: "Resources belong to the program, not to a core, and any core of the program may run a section on any of them. A thing held inside a resource names the program and the resource that made it, and only that resource uses it. A section that reads it through its `Held` on any other resource panics, naming both, and that resource is dead from then on, as after any section that panics. Only that read is checked: a value copied out of a `Held` elsewhere, as by a body before its section starts, is not, so a kind reads a held thing through its `Held` inside the section that uses it. *(Proposed with `docs/prds/geometry-on-the-core.md`, following from Leo's ruling Q2 of 2026-12-16, esc-10611-1; it replaces the reach of esc-10571-3's Q4.)*" Earlier in the same paragraph, "What a result holds inside a resource is released, on that resource's thread," becomes "What a result holds inside a resource is released, on a thread of that resource,".
- 5.5, second paragraph, replace its first three sentences with: "A holder may outlive the core, and a core may be dropped while its program lives: its results keep their held things, and the resources stay with the program. When the program is dropped, each of its resources stays on its threads until every thing made in it has been released, or, if the resource is dead, dropped, and the resource is then dropped there. Where no resource keeps a held thing (O11), a host that lets go of every answer, drops every core and then drops the program has every such release run and every resource dropped before the drop returns, unless a store taken from a core still holds its things." After the paragraph's sentence "When the process exits, nothing still held is released and no resource is dropped, so neither may be the only thing that undoes an effect outside the process." and before its marker, add: "A child process is such an effect. A resource that starts child processes ties each child's life to the process that started it, so that the child ends when the process ends, however it ends, a `process::exit` that runs no destructor included. *(Leo's ruling Q18 of 2026-12-16, esc-10611-1; Part C.)*" Later in the paragraph, "the resources still waiting after their core is gone" becomes "the resources still waiting after their program is gone".
- 2.2, O11's last sentence, "It is tested per resource: with every thing let go, dropping the core drops the resource before the drop returns." becomes "It is tested per resource: with every thing let go and every core dropped, dropping the program drops the resource before the drop returns."
- 10, first bullet, "The only threads the core starts are those of resources." becomes "The only threads started for the core are those of its program's resources."
- 10, second bullet, "A section given to `cx.exclusive` runs on the thread of the resource it borrows: the kernel's own thread, a worker for an FEA or a solver library." becomes "A section runs on a thread of the resource it borrows: the kernel's own thread for an exclusive resource, one of its threads for a concurrent one. A resource that is a client of worker processes runs each section on one of its own threads and waits there for its worker, so a concurrent one serves several workers at once." Its sentence "The kernels need the exclusivity anyway: OCCT runs on one thread, and gmsh and the SolveSpace library each sit behind a process-wide lock." becomes "A resource type says whether it needs exclusivity: OCCT runs on one thread, the SolveSpace library sits behind a process-wide lock, and gmsh runs in worker processes."

Log rows: one per section changed (2.2 O11, 2.3, 2.4, 5.5 four times, 10 three times), each giving the text before and after, forced by leaf α's tests (scenarios K1 to K5, K11 and K13), task: leaf α.

**E3. Example 6 (Part B), Q5; and its two passages the ruling changes.**

- "There is one realize node per instance, representation and tolerance class, as in the original design: `root/a/body/brep`, `root/a/body/mesh[class]`." becomes "There is a realize node per operation of a body's description that has operands, a primitive being made in its consumer's section, and a tessellate node per body, keyed by the tolerance class it reads: `root/a/body/brep`, `root/a/body/mesh`."
- The bullet "Move `b`: the list changes. No kernel work." becomes "Move `b`: the parent's list changes, with no kernel work for the list. What reads `b`'s placed body (a measure of it, a parent's union) is made again; `b`'s own shape and mesh are found."
- Replace the paragraph "One thing this example does not settle. ... Which is right is a question for the geometry design." with:

> Inside the parent, `self.a.body` is `a`'s description under `a`'s `at` transform, and the parent's description holds it (Leo, 2026-12-16; Part C). Making it needs no kernel. A child with no `at` is placed by the identity, and its description is read unchanged. So `union(self.a.body, self.b.body)` has the volume of both pegs, 10000 mm³, where the built engine gives it the volume of `b` alone. The spec's idiom of placing a child body by hand with `translate(self.inner.body, ...)` moves an already placed body.

The figures: `a` is 10 × 10 × 20 mm, 2000 mm³; `b` is 20 × 20 × 20 mm, 8000 mm³; 50 mm apart they are disjoint whether `box` is centred or corner-anchored. Unplaced, `a` lies inside `b` in either convention. Row (offered): `| <date> | Example 6 | Two passages and the open point replaced | Leo's ruling Q5 of 2026-12-16 | leaf χ |`

**E4. Sections 2.2 and 5.6, Q7 and #10611 G.2.**

- 2.2, in the code block after `content`, add: "`// How two results compare, for a kind that does not hash them by value. Default: cannot compare.`" and "`fn compare(a: &Self::Out, b: &Self::Out) -> Comparison; // identical, within tolerance, differs, cannot compare`".
- 5.6, "A kernel operation is if the kernel is, which one probe supports; the PRD lists the test that would settle it." becomes "A kernel's result claims nothing until probed: for each kernel and family of operations, a probe makes the same things twice, in fresh processes and in both orders, and compares the bits; a family that passes may claim deterministic results at that engine version only (Leo, 2026-12-16; Part C)."
- 5.6, "of a result its kind does not hash by value the core holds no bits it can see, and only the requests are compared. The core counts the sampled re-runs whose bits it could not compare." becomes "of a result its kind does not hash by value, the two results are compared by the kind's `compare` where it can compare them, and otherwise only the requests are compared. The core counts the sampled re-runs it could compare by neither."
- 5.6, first bullet, "a result its kind does not hash by value is not compared" becomes "a result its kind does not hash by value is compared by the kind's `compare`, where it can compare them".

Log rows: 2.2 and 5.6 (three changes), forced by leaf κ₁'s tests; task: leaf κ₁.

**E5. Section 10 and Q10.** "Kernel calls cannot be interrupted, so such a section delays more urgent work on the same resource by its own length. The PRD lists this as an open item." becomes "Some kernel calls can be interrupted, and a section passes its cancel to them; the rest delay more urgent work on the same resource by their own length. `docs/prds/geometry-on-the-core.md` measures it on a real design (its leaf μ), and a decision task carries the remedies to Leo (Q10, 2026-12-16; Part C)." Log row: section 10, leaf χ.

**E6. Part C and Part D, Q1 to Q24, for both plans.**

- Under "Ruled", a new bullet: "**Geometry on the new engine** (2.2, 2.3, 2.4, 5.4, 5.5, 5.6, 9 and 10; Examples 6 and 7) was ruled on 2026-12-16, on escalation esc-10611-1, in the design sitting of task #10611 (session team-reify-10611-1188760), on the drafts of `docs/prds/geometry-on-the-core.md` and its sibling for meshing and FEA, and in his approval of both. Each pick is given in his dialog's words. Q1, the scope: "Two plans, one design". Q2, who owns a kernel: "The program owns it. Do not assume that all kernels will need to be single threaded nor accessed exclusively (AIUI OCCT does, but we may later have a geometry kernel that is natively multithreaded and/or reentrant and I don't want our design to be unable to take advantage of that)". Q3, kernels: "At least OCCT + gmsh now; probably others later." Q4, naming parts: "Two layers". Q5, `self.a.body` in a parent: "Placed". Q6, tolerance: "Setting flows down; purpose checks". Q7, determinism of kernel results: "Not until probed". Q8, warm starts in trials: "Cold for now, with a trigger". Q9, a store for FEA results: "Later, on a trigger". Q10, a long kernel call: "Measure, then decide". Q11, passing faults: "None now". Q12, a sampled field's out-of-bounds warning: "In each reader's result". Q13, the implicit-solids leaves: "Hand to the new decision task". Q14, loads: "Into plan 2". Q15: "Neither changes here". Q16, the one held arm for the description value: "Release for that one arm". Q17, the old engine's other geometry checks: "Yes, the capstone waits". Q18, gmsh: "Keep D-A: worker now"; so a resource may be a client of worker processes, and one with child processes ties their lives to reify's (5.5). Q19, TractionLoad and BodyForce: "At the language level, direction and scalar. Internally, any represent that works well is acceptable to me (it's an implementation detail)". Q20, a gmsh worker that fails for reasons outside the design: "One new passing fault"; a worker that died without the request explaining it, or ran past the host's deadline, is returned in place of a result and never stored; too big is a stored result through the element budget; a pool whose worker cannot start is a dead resource; Q11's "None now" stands for everything else. Q21, the meshing-service plan's tasks: "Plan 2 builds them itself". Q22, a body handed down into a sub with an `at`: "Re-expressed; stays put"; the sub sees the body through the inverse of its own `at`, and a parameter is not drawn as a body of the sub. Q23, an `Output` inside a purpose: "Stays unaccepted; leave the spec". Q24, the code that drives face and edge naming through each operation's history: "Release the move"; the make-a-shape leaf moves six functions out of `engine_build.rs` into the kept file beside their helpers, with no change in behaviour. He was also told, and let stand: a definition sets its tolerance class with a block-level `#precision(<length>)`; one process holds one OCCT; labels keep exactly their present meaning; export carries the old engine's rule and display is a separate set; OCCT's booleans honour cancel; a body is drawn and exported where it is made; one corpus runner in the instance crate; a geometry member always answers its description; STEP export writes to memory; a section extracts sub-shapes under fresh ids and releases them."
- Under "Left to later designs", the bullet "**The geometry design:** what `self.a.body` means ... and has no further contribution yet." is replaced by "**Geometry, after the geometry design:** implicit bodies on OpenVDB (the decision task filed for Q13); a second kernel instance, holding background kernel work, or cancelling and re-running it (the decision task leaf μ of `docs/prds/geometry-on-the-core.md` files); warm starts in trials (the decision task filed for Q8)." Its last sentence, on resources after their core is dropped, stays.
- The bullet "**Warm starts under a view** (5.7)": "Letting trials start warm returns as a step of speed under the design of the geometry and compute kinds (#10611), and is ruled there." becomes "Leo ruled on 2026-12-16 that trials stay cold, and the decision task filed for Q8 holds the question."
- In the Ruled bullet "What becomes of a resource and its held things after its core is dropped", the item "Left to the geometry design (#10611): ..." gains "(Where this now stands: Q2 of "Geometry on the new engine", below.)"
- Part D, the bullet "**A store that outlives the process.**" gains, before its marker: "For FEA results it waits under the bookmark filed for Leo's ruling Q9 of 2026-12-16 ("Later, on a trigger"); `docs/prds/v0_3/persistent-fea-cache.md` is its spec for layout, garbage collection and the command line, and its key is rewritten under 5.3."

Rows (offered): one per Part C and Part D change, leaf χ.

**E7. Section 5.6, the declared tolerance (moved from plan 2).** After the bullet "**A result does not show how it was reached.** ...", add:

> - **A result that a solve may read as a number declares its tolerance.** A kind whose result is a value a solve may read as a number, and that is not deterministic, declares with the result a tolerance: how far the result may be from one computed cold from the same inputs, in the result's own units. A result made of several such numbers declares one per declared field. A realized shape declares none: a solve reads a shape only through such a kind. How a tolerance is carried through an expression that reads the value is the solve's (tasks #11859 and #11860). *(Proposed with `docs/prds/geometry-on-the-core.md`, from Leo's requirement of 2026-12-09 on declared tolerances (`docs/solve-specification.md` Part 6) and the pointer of 5.6 to task #10611.)*

Log row: `| <date> | 5.6 | Added the bullet "A result that a solve may read as a number declares its tolerance" | leaf ζ₁'s measure tests | leaf ζ₁ |`

**E8. Section 5.4, Q22.** After the bullet "**Geometry.** A shape is in its instance's own frame and the parent places it.", add:

> - **A shape handed down is re-expressed.** A shape given to an instance as an argument is expressed in that instance's frame: where the instance has a placement, through the inverse of it; where it was made by an expression, as given. A shape is a body of the instance that makes it, and of no instance it is handed to. *(Leo's ruling Q22 of 2026-12-16, esc-10611-1; Part C.)*

Log row: `| <date> | 5.4 | Added the bullet "A shape handed down is re-expressed" after "Geometry" | Leo's ruling Q22 of 2026-12-16 (esc-10611-1, Part C) | leaf χ |`

## 7. Decisions

### 7.1 Leo's rulings (not reopened)

- **R-A** (2026-12-15) The engine's version: "D: the core, at the section (Recommended)". Every kernel kind calls OCCT only inside a section on its resource; the OCCT resource reads its version from the loaded library (5.3). Every leaf that adds an engine-calling kind depends on #12077.
- **R-B** (2026-12-15) O16: "O16, binding the section (Recommended)". Each O16 breach is fixed in the section that would leave it (5.3).
- **R-C** (2026-12-15) O13 and O17: a kernel error is a value; a passing failure is never stored; no panic in a section, release, `content`, `declares` or `steps`; a release never blocks on a body or the host (5.3).
- **R-D** (2026-12-17, decision task #12205) `Core::drain` and releases. The released-once check (#10953) found that `drain` on one core returns before a release that runs on another core's resource (its finding F1): the count a drain waits on is the making core's. Leo asked: "Is there a reason that we want drain to wait for trim (or any other release)? What does specifying that it must wait cost us?" Told that only the core's own tests call `drain`, and that kernel memory, shutdown and answers do not rest on the wait, they were offered, beside rewording the docs to what is built (a): "(d) `drain` promises nothing about releases. The settled moment tests need comes from whatever owns the resource, on the count its thread already keeps ..., which belongs to no core. The per-core counter, the release report, the route in every held thing and rule 7 all go." Asked "(d) as an amendment to rule 7, or keep the per-core wait and take (a) alone?", they answered: "Yes, (d)". Built by leaf α (5.2 rule 7; D28).
- **Q1** "Two plans, one design (Recommended)". This is plan 1, geometry on OCCT.
- **Q2** "The program owns it. Do not assume that all kernels will need to be single threaded nor accessed exclusively ..." (5.2, leaf α).
- **Q3** "At least OCCT + gmsh now; probably others later." Manifold is a bookmark (section 11).
- **Q4** "Two layers (Recommended)" (5.7, leaf θ, E1).
- **Q5** "Placed (Recommended)" (5.5, leaf γ, E3).
- **Q6** "Setting flows down; purpose checks (Recommended)" (5.5, 5.11; D9 on the syntax).
- **Q7** "Not until probed (Recommended)" (5.10, leaves κ₁ and κ₂, E4).
- **Q8** "Cold for now, with a trigger (Recommended)". Plan 1's kinds run cold under a view (5.6). Plan 2 files the decision task.
- **Q9** "Later, on a trigger (Recommended)". Nothing of plan 1 is stored outside memory. Plan 2 files the bookmark; χ lands its Part D bullet.
- **Q10** "Measure, then decide (Recommended)" (5.13, leaf μ, E5).
- **Q11** "None now (Recommended)". Kernel errors are sorted as 5.3 says; no `OutsideFailure` variant is added by plan 1.
- **Q12** "In each reader's result (Recommended)". No field reaches plan 1; the ruling rides on the implicit-body decision task (section 11).
- **Q13** "Hand to the new decision task (Recommended)" (section 11).
- **Q14** "Into plan 2 (Recommended)". Plan 1 gives plan 2 selectors and ordinals (5.7); load targets are plan 2's.
- **Q15** "Neither changes here (Recommended)". #4136 re-fires when #10611 closes; #11860 hosts the pose solver; a sketch's solve is decided when the sketch work reaches the new core.
- **Q16** "Release for that one arm (Recommended)". Leaf β is released by name (`metadata.old_core_release`) only to add one arm to held `crates/reify-eval/src/lib.rs::value_type_kind_matches`. Nothing else in held files.
- **Q17** "Yes, the capstone waits (Recommended)". Decompose adds an edge from capstone #10552 onto the bookmark for the old-engine geometry checks plan 1 does not carry (section 11).
- **Q18** "Keep D-A: worker now (Recommended)" (plan 2's: gmsh runs in the meshing-service plan's worker subprocess, `docs/prds/v0_6/meshing-service.md` D-A). For plan 1: a resource may be a client of worker subprocesses, several at once, and one with child processes ties each child's life to reify's (5.2 rules 11 and 12, E2).
- **Q19** (plan 2's) TractionLoad and BodyForce: "At the language level, direction and scalar. Internally, any represent that works well is acceptable to me (it's an implementation detail)". χ lands its Part C bullet.
- **Q20** (plan 2's) a gmsh worker that fails for reasons outside the design: "One new passing fault (Recommended)". A worker that died without the request explaining it, or ran past the host's deadline, is returned in place of a result and never stored; too big is a stored result through the element budget; a pool whose worker cannot start is a dead resource (α's fallible make). Q11's "None now" stands for everything else. χ lands its Part C bullet.
- **Q21** (plan 2's) the meshing-service plan's tasks: "Plan 2 builds them itself (Recommended)".
- **Q22** a body handed down into a sub that has an `at`, as an argument: "Re-expressed; stays put (Recommended)". The sub sees the body through the inverse of its own `at`, so a body is always expressed in the frame of the instance reading it. A parameter is not drawn as a body of the sub. Cost told to him: moving the sub changes what it was given, so its shapes are made again (5.5, 5.8, E8).
- **Q23** an `Output` inside a purpose: "Stays unaccepted; leave the spec (Recommended)". Nothing built; the spec sentence is removed at the switch (#10551). That answers #10611 details E.3, first half.
- **Q24** the code that drives face and edge naming through each operation's history lives only in held `crates/reify-eval/src/engine_build.rs` (`populate_attribute_history`, `populate_local_feature_op`, `populate_single_parent_sweep_op`, `populate_loft_op`, `populate_boolean_op`, `parent_handles_for_op`; about 700 lines): "Release the move (Recommended)". As put to him: plan 1's make-a-shape leaf is released by name to move those six functions out of held `engine_build.rs` into the kept file beside their helpers (`topology_attribute_propagation.rs`); `engine_build.rs` then calls them; a mechanical move with no change in behaviour, and both engines share one copy (5.7, leaf ε).
- **Told to Leo and standing:** the Q6 reading (D9); one OCCT per process (D13); labels keep exactly today's meaning and no primitive attaches one (D21, cut); export carries the old engine's rule (each definition's final body) and display is a separate set; OCCT's booleans honour cancel; a body is drawn and exported where it is made (7.2); one corpus runner in the instance crate (D24); a geometry member always answers its description (D26); STEP export writes to memory (5.3); a section extracts sub-shapes under fresh ids and releases them (5.3).

### 7.2 The design session's decisions (each this plan's choice; say if wrong)

- **L1, L2, L13, L14** are plan 2's. Nothing of plan 1 bears on them.
- **L3** Every kernel call runs in a section; plan 1's first costly kind (realize) is looked at for #12119 by leaf μ (5.13).
- **L4** The O16 breaches in OCCT (tessellation's triangulation, the volume fallback's triangulation, the STEP schema static) are fixed inside the sections (5.3).
- **L5** *Replaced twice.* A count per id breaks a second extraction; a by-ordinal query surface cannot answer the queries the kept code issues. A section extracts sub-shapes uncached under fresh ids, and releases every one before it returns; no sub-shape id leaves a section (5.3).
- **L6** OCCT's non-test panic sites become errors in leaf δ (5.3).
- **L7** OCCT's version is read at run time, checked against the SONAME, and the wrong constant is corrected (5.3).
- **L8** *Replaced.* STEP is written to memory through `WriteStream`; the new path makes no temp file (5.3).
- **L9** An OCCT held thing is an id, so off-thread use without an engine call is impossible; a finding, no sentence (5.3).
- **L10** Program-owned resources subsume `ResourceReach`: it is removed, and the program is the reach in the sense of 5.2 rule 6 (E2).
- **L11** Two resources of one type in one program are addressed by an id, which a body names; the core side lands in α though no real kernel uses a second instance yet (5.2).
- **L12** Geometry compares by content: a description by value, a realized shape by its key and a nonce until probed. Only places are listed (5.6, 5.8).
- **A body is drawn and exported where it is made** (told to Leo, 2026-12-16). A geometry member is a body when its description's root operation is made in its instance: a parameter whose default is a geometry call is one (as the old compiler's third-pass arm in `crates/reify-compiler/src/entity.rs` realizes it); a bare read of a parameter given by argument (Q22, or an `Output`'s `subject`), of another instance's body or of another member, and a parameter defaulted to one, is not (5.5, 5.8, ν).
- **The kept naming and selector code is called where it lives** (withdrawing an earlier leaf ε₀). `reify-eval-geometry` depends on `reify-eval`, as plan 2's new crate does for its compute functions (its P1); the kernel bound is widened in place by the leaf that first needs each function (D23).
- **The decisions on the second review** (2026-12-16): one corpus runner in the instance crate, and the geometry member row split from the kernel slot (D24, D26); `exclusive` stays unbounded and `Concurrent` is opt-in; sub-shapes under fresh ids; STEP to memory.
- **The decisions on the first review** (2026-12-16): the section request names its resource; drawing and export carry the old rules as two sets; a geometry call is refused only after its operands are read; each kind's leaf registers its own id; the builtins' names move to `reify-builtins`, and one reader request serves geometry and compute calls; the kept naming code is reused inside sections; realize honours cancel; kernel errors are sorted; `DeclaredTolerance` and its contract sentence are plan 1's, and plan 2 reads plan 1's `mesh`.

### 7.3 This plan's choices (each: say if wrong)

**D1. The description is a new `Value` variant.** *Why:* geometry flows through `if`, `match`, lists, user functions, structure values and `let`s, which the evaluator already handles for every value; a separate representation would need a second evaluator for geometry expressions. *Cost:* one arm in a held file, released by Leo for β alone (Q16), and an arm in each exhaustive `Value` match of kept code. *Alternative:* the geometry kinds walk a unit's tree themselves; two evaluators.

**D2. The consumer gate is passed on the core, instance and solve plans' basis** (section 4), with a real design added.

**D3. Where things live** (5.1). The geometry member kind, placed reads and the two sets in the instance crate, whose library stays kernel-free; the kernel kinds in a new crate.

**D4. Realize is one node per operation that has operands** (5.6). *What it does not share:* a placed node makes its own primitive and transforms it, and OCCT's transform copies the shape. *Cost:* a held B-rep per intermediate operation stays in the store while reachable; the litter-tray bottom deck writes 31 operations over operands (`translate`, `rotate`, `fillet`, `difference`, `union_all`; counted 2026-12-16). *Alternative:* one realize node per geometry member. Leaf μ's measurement says if the cost of nodes matters.

**D5. A mesh is hashed by value.**

**D6. Measures, selections and export bytes are hashed by value.**

**D7. The O16 fixes, the uncached extraction and the in-memory STEP writer are new entry points in OCCT; the old engine's are unchanged** (rule 4). `indices_of` gains a read of a fresh id's recorded ordinal ahead of its cache, which no old-engine call reaches.

**D8. The value-level lowering of an operation has one home, shared by both engines.** The old per-family functions of `crates/reify-eval/src/geometry_ops/compile/<family>.rs` (kept), such as `primitive.rs::prim_box`, take a `reify_compiler::PrimitiveKind`, the arguments as `CompiledExpr`s and the old engine's `OpEnv`, and `reify-ir` cannot depend on `reify-compiler`. So only their value-level core moves: evaluated argument values to a `GeometryOp`, keyed by the builtin's name from `reify-builtins`, in `crates/reify-ir/src/geometry/lowering.rs`. Each old function keeps its signature and calls the moved core. Each family's exhaustive `compile_<family>` match still dispatches every kind, and the held `engine_build.rs`, which calls `compile_geometry_op_in`, is untouched by D8. Leaf ε escalates if the core cannot be shared under the crate graph or without a held edit; it never copies a table.

**D9. "A member of a definition" is a block-level `#precision(<length>)`** (told to Leo; it stands). The form parses today (`module_pragmas.rs::warn_block_level_precision` collects it). The old compiler's warning that it is ignored stays until the switch; task #10551 gets the note.

**D10. The tolerance class is the written length, compared exactly.**

**D11. A geometry `let` in a purpose's body is a cell of the purpose instance.** The open rows of `purpose-evaluates-geometry-queries` become: `purpose[1]` satisfied; summary `violated 0 undetermined 0 failed 0`, which the entry's note gives as the evaluated answer.

**D12. The entry `purpose-conforms-is-measured-not-scalar` waits on the bookmark of section 11.**

**D13. One live OCCT resource per process** (told to Leo; it stands). Its source is reify's wrapper doc, the header of `handle.rs`; it goes to Leo again in μ's decision task.

**D14. STEP export sets a fixed header timestamp.** OCCT's writer stamps the time of day, which breaks O1 and O14.

**D15. The kind's comparison for a shape is a fingerprint**: a hash of OCCT's serialization, recorded in the section that made it. Open question 3.

**D16. #11889 lands first and adds a kind's judgement of tolerance; κ₁ extends that into the one comparison method** of four answers (SPOT). κ₁ depends on #11889.

**D17. A measure or selection result carries its declared tolerance; carrying it through an expression into a solve is the solve's** (#11859, #11860).

**D18. Plan 1 files the implicit-body decision task, the Manifold bookmark and the bookmark of the old engine's other geometry checks; plan 2 files the warm-start decision task (Q8) and the FEA disk-store bookmark (Q9).** χ lands the contract's Part C and Part D bullets for all of them.

**D19. The documentation rule: the same exception as the instance and solve plans** (their D6 and D7). The obligation is written onto #10551 at decomposition: the meaning of `self.a.body` with an `at` (and the language specification's §8.3 idiom), a body handed down, which members are bodies, block-level `#precision`, `RepresentationWithin` naming the setting, the query list and the selector forms, collection subs not drawn, and removing the spec sentence on an `Output` inside a purpose (Q23).

**D20. Export is a kind whose result is bytes; the session layer writes the file** (5.9).

**D21.** *Cut* (told to Leo): no primitive attaches a label (5.7).

**D22. `split` answers "not built yet"** naming the bookmark of section 11.

**D23. The kept naming and selector code is called where it lives, its kernel bound widened in place** (5.7; the design session's decision). *Why:* moving about 8.8k lines that many pending tasks name in `metadata.files` and delivered checks would flip their checks and conflict with their branches; plan 2 makes the same choice; `scripts/crate-strata.json` has no rule against `reify-eval-geometry` depending on `reify-eval`. *Cost:* the new crate compiles the old engine's crate until the switch; the capstone's deletion of the old orchestration must keep these modules (section 11).

**D24. One corpus runner, in the instance crate, with a dev-dependency on the geometry crate** (5.1; the design session's decision, told to Leo). It replaces an earlier plan of two runners: a second runner reusing the first as a library behind a feature would red `reify-test-support-is-dev-only`. *Cost:* `reify-eval-instances` becomes a crate whose tests touch OCCT, in `scripts/occt-touching-crates.txt`, and δ pays the full gate.

**D25. `DeclaredTolerance` lives in `reify-ir`.** `reify-eval-solve`, plan 2's compute kind and the measure kinds all read it.

**D26. The geometry member row is split from the kernel slot** (5.1; the design session's decision, told to Leo). A geometry member answers its description on any host. Scenario G1 and the unsupplied entry keep testing an empty row with the row emptied in their own setup, as the entry's note offers; no expectation is edited.

**D27. Leaf α is a leaf of its own, and depends on #12077** (5.2, section 12.2 α, section 14). #12077 (pending, no commits) adds an engine name and version when a resource is added, with contract words it brings to Leo itself. Leaf α changes the same API to add resources to a program, and makes the engine version something the resource's make returns. #12077's own text allows that ("The resource type reads the version from the loaded library where the library allows; otherwise the host gives it"). α's contract text (E2) is written against #12077's text as Leo rules it. *Why:* α stays out of #12077's escalation so that #12077 is not delayed. *Alternative:* fold α into #12077's escalation.

**D28. `Core::drain` is removed, and the program gives the wait for releases** (5.2 rule 7; on Leo's ruling R-D; the removal is this plan's choice, say if wrong). *Why:* only the core's own tests call `drain` (109 calls in 36 test files at main `6a8c9c17d3`; none in the instance, source or FEA-test crates or the GUI), and nothing a host needs rests on its wait: a release is queued on the same queue as its resource's sections, so it runs before any section asked later; a dropped core's resources serve on until every thing they made is released; and taking in a release's report only lowers a count. The wait is what made a held thing name a core at all, and so what raised the question of which core: the maker's, as built, or the one that let go, as the doc of `Core::trim` read. That gap is finding F1. Without the wait, `drain` does what `run` does: `run` ends only on `Turn::Idle`, which needs `InFlight::running()` at zero, and that counts every section started and not yet delivered. Keeping the name would leave a test that leaned on the old wait passing by timing; removing it makes each caller a compile error to be decided: `run`, or `run` and the program's wait. *Cost:* the calls in the core's tests change in α, the released-once check among them, with the three skills that name `drain`; a host that wants a settled moment holds its program, or reaches it through a core.

## 8. Preconditions, and what was verified

Verified at main `b0a9efd592` and `b8c32ea6a3` on 2026-12-16 by reading code and task records, and from reviewers' readings at `00257efef8` and `b8c32ea6a3`. Nothing was built or run.

| Assumed | Checked how |
|---|---|
| A section names its resource only by type, and its closure is opaque | read: `cx.rs::Cx::exclusive`; `mailbox.rs::SectionAsk`; `rerun.rs` compares `Asked::Section(TypeId)` |
| A resource is keyed by type; a second of one type panics | read: `resource.rs::Resources::add`; pinned by `tests/eval_core/building.rs` |
| `exclusive` is unbounded today, and called with foreign types | read: `cx.rs::Cx::exclusive<R: 'static, ...>`; the core's tests call it with `Vec<i64>` (12 lines in `crates/reify-eval-core/tests`) |
| `Release` takes `&mut R`; jobs run through `&mut dyn Any`; reports go out on one channel captured at add | read: `held.rs::Release::release`; `job.rs` (`SectionRun`, `ReleaseRun`, `Report`, `Job::Stop`, `SectionFault`); `resource.rs::Resources::add` (`reports_in` cloned into the thread) |
| `Core::drain` waits for releases on a count that is its own core's, and only the core's tests call it | read at main `6a8c9c17d3` (2026-12-17): `executor.rs::Executor::drain`; `resource.rs::Resources::start`, `pending_releases`; `held.rs::ReleaseHome::send`; `git grep` for `.drain()` over `crates/` and `gui/`. The released-once check holds the gap in a test, `released_once::reach::another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last` |
| Without that wait, `drain` is `run` | read at the same commit: `executor.rs::Executor::run`, `turn` and `Turn` (two variants); `serve/section.rs::InFlight::running` (sections started and not yet delivered) |
| Reach between cores is a `ResourceReach` | read: `reach.rs::ResourceReach`; `host.rs::Core::add_resource_in`; used in `tests/eval_core/toy.rs` |
| A dead resource has a passing failure; there is no way to report one without a panic, nor a failed make | read: `failure.rs::ResourceDeath` has `MakePanicked`, `SectionPanicked`, `ReleasePanicked` only. α adds the failed make and the report |
| A section's cancel is a shared flag | read: `cancel.rs::Cancel` wraps an `Arc<AtomicBool>`; `section.rs::Section::cancelled`, `Section::progress` |
| OCCT polls a cancel latch in booleans | read: `OcctKernel::execute_with_history_controlled`; `reify-ir/src/op_control.rs::OpControl`, `CancellationHandle` |
| The O11 test pattern exists to copy | read: `past_the_core.rs::a_core_dropped_once_its_host_let_go_of_every_answer_releases_and_tears_down_its_kernel_before_the_drop_returns` |
| A key holds no engine version | read: `recipe.rs::Recipe` holds a kind and version only; #12077 pending, no commits |
| The re-run samples deterministic claims and compares a result not hashed by value by requests | read: `rerun.rs`; `determinism.rs::a_rerun_of_a_result_not_hashed_by_value_compares_its_requests_alone`; `counters.rs` |
| The geometry row is empty; a reader of a kindless member is blocked; the runner builds `MemberKinds::built()` | read: `member_kinds.rs::BUILT`, `MemberKinds::built`; `tests/corpus_runner/host_scenarios.rs::scenario_g1`; entry `other/unsupplied-member-kind-fails-others-answered` and its note; `tests/corpus_runner/solving.rs::solving_host_and_kinds` (the solve plan's host file) |
| An outside kind can be registered, and a resource added, on the instance host | **not as built**: solve leaf β (#11835, pending) builds it in `host/core_calls.rs::OnCore`; γ depends on it |
| The evaluator can ask its reader mid-expression | read: `reify-expr/src/reader.rs::PendingReader` (`read`, `make`, `open`, `function_not_called`); γ adds one request |
| `reify-expr` cannot read the compiler's builtin names | read: `scripts/crate-strata.json`, rule `expr-compiler-independent`; `crates/reify-expr/Cargo.toml`; `reify-builtins` is in the spine stratum |
| A dev-dependency of the instance crate on the geometry crate reds no strata rule; a library behind a feature would | read: `scripts/crate-strata.json` (`crate_rules`: `kernel-crate-deps`, `geometry-deps`, `compute-contract-spine-only`, `expr-compiler-independent`, `production-not-on-test-support`, `reify-test-support-is-dev-only`); `assert-crate-strata.py` skips dev-dependencies |
| `reify-eval-geometry` may depend on `reify-eval` | read: both are in the `engine` stratum; no `crate_rules` entry names either as a `from` |
| The old lowering is keyed by the compiler's kinds and reads `CompiledExpr` | read: `geometry_ops/compile/primitive.rs::prim_box`; `compile_primitive`, the family's exhaustive match over `PrimitiveKind` (one `compile_<family>` per family since selector-resolution-factoring κ #9297) |
| The naming drivers are held, and what they use | read: `engine_build.rs::{populate_attribute_history, populate_local_feature_op, populate_single_parent_sweep_op, populate_loft_op, populate_boolean_op, parent_handles_for_op}`; the items between them (`ParentHandles`, `build_cap_vertex_index_lists`, `try_extract_sweep_cap_vertex_data`, used only by them; `TopologyCorrespondenceDropTally`, used by the build loop); their callers in `engine_build.rs` and `engine_build/tests.rs`, `engine_build/populate_local_feature_tests.rs`; `record_solid_attribute` already in `primitive_attribute_seed.rs` |
| The kept naming code keeps no engine state, and its bound reaches generic helpers | read: `topology_attribute_propagation.rs::propagate_attributes_via_brepalgoapi_history`, `primitive_attribute_seed.rs::seed_primitive_attributes`, `topology_attribute_resolver.rs::resolve_unique_by_attribute`, `selector_resolve.rs::resolve` and `resolve_with_attributes`; `reify-ir/src/kernel_calls.rs` (`extract_*<K: GeometryKernel + ?Sized>`); `selector_vocabulary_v2.rs` (`faces_perpendicular_to` and others); `topology_selectors.rs` calls `kernel.tessellate` outside its tests |
| `indices_of` leans on the parent's extraction cache, and OCCT operations call it | read: `shape_store.rs::ShapeStore::indices_of` calls `sub_shapes`; `execute.rs` (draft and local-feature faces and edges) and `history.rs` call `indices_of` |
| A sub-shape keeps its parent link | read: `shape_store.rs::ShapeStore::parent_of`, the `parent_handle` map |
| The face record of the old code holds a definition name | read: `reify-ir/src/geometry_id.rs::ModEntry`; `FeatureId::Realization(RealizationNodeId)` |
| `Value` has no geometry description; adding one touches a held file | read: `crates/reify-eval/src/lib.rs::value_type_kind_matches` matches every variant with no wildcard (Q16) |
| The one enumeration | read: `ShapeStore::indices_of`; `handle.rs::OcctKernelHandle::tessellate_with_topology`; `reify-ir/src/geometry/boundary_topology.rs::TessellatedBody` (its header); task #8284 done |
| OCCT tessellation and the volume fallback triangulate the stored shape | read: `occt_wrapper.cpp::mesh_shape_once`; `mesh_based_volume`, reached from `volume_measurement` |
| OCCT's transforms copy the shape | read: `occt_wrapper.cpp`, `BRepBuilderAPI_Transform(shape.shape, trsf, true)` |
| STEP can be written to memory | read: `/usr/include/opencascade/STEPControl_Writer.hxx` declares `WriteStream(std::ostream&)`; `Standard_Version.hxx` gives `OCC_VERSION_COMPLETE` "7.8.1"; today `cpp/step_io.cpp` writes through `mkstemp` of `/tmp/reify_step_XXXXXX` and sets no timestamp |
| How OCCT's out-of-memory lands | read: `occt_common.h` (`wrap_occt_call`'s catch arms: `Standard_Failure` to `Native`, `std::exception` to `Internal`); `ffi_fault.rs::FfiFaultKind` |
| The kernel error variants | read: `reify-ir/src/geometry/error.rs` (`GeometryError`, `QueryError`, `TessError`, `ExportError`, `KernelFault`) |
| OCCT's non-test panic sites | read: `step_document.rs`, `topological_weld.rs` |
| OCCT's version constant is wrong; the SONAME is recorded, and may be absent | read: `register.rs::OCCT_KERNEL_VERSION`; `lib.rs::occt_soname` returns `option_env!("REIFY_OCCT_SONAME")` |
| A new OCCT-linking crate changes verify-pipeline files | read: `scripts/occt-touching-crates.txt`; `scripts/gen-nextest-config.sh`; `tests/infra/test_occt_gated_scope.sh`; `scripts/verify-pipeline-paths.txt` |
| Today's display and export rules | read: `geometry_ops.rs::surface_subtree` (skips `is_query_only`, set only for the hoisted `__geoq_<N>` arguments, per `non_final_realization_indices`' comment); `geometry_ops.rs::non_final_realization_indices`; `walk_placed_realizations` skips `sub.is_collection`; `sub-placement-and-surfacing.md` §3 rules 1 to 3 and §10 |
| Which members the old compiler realizes | read: `crates/reify-compiler/src/entity.rs` (the third-pass arm for a `Solid` parameter with a geometry-call default; `LetKind::CrossSubGeometryAlias` emits none) |
| An `Output`'s parameters | read: `crates/reify-compiler/stdlib/io.ri` (`format`, `version`, `resolution` default 0.1 mm, `include_materials`, `include_colors`, `pane`, `style`, `path`, `subject : Solid`) |
| Labels today | read: `elastic_static.rs` (`SYNTHETIC_CLAMP_FACE`, `BOX_FACES`); `selector_resolve.rs::resolve`, its `LeafQuery::Named` arm; `geometry_ops.rs::cap_kind_translation`; task #4829's text |
| The pose solver's inputs | read: `crates/reify-constraints/src/relate_solve.rs` (`Operand.datum`: a realized local `Axis`, `Plane`, `Direction` or `Point`; `RelationInstance`; `solve_frame_outcome`) |
| `#precision` inside a definition parses; the second output reads no pragma but `no_prelude` | read: `module_pragmas.rs::warn_block_level_precision`; `reify-eval-source/src/module_context.rs` |
| The waiting entries | read: `waiting.toml` row `10611 = 4`; `waiting-on-geometry/` (three); `solve-not-built/nondeterministic-result-duty-away-from-the-edge` |
| The litter-tray top deck's sieve is a long OCCT call | read: task #5317, "4590→121.6s" on the old engine |
| No leaf edits a held file but the two released | checked each leaf's file list against `docs/notes/old-evaluation-core-hold.toml`: β's arm (Q16) and ε's move (Q24). The kept files ε and θ widen in place (`primitive_attribute_seed.rs`, `topology_attribute_propagation.rs`, `selector_resolve.rs`, `topology_selectors.rs`, `selector_vocabulary_v2.rs`, `reify-ir/src/kernel_calls.rs`, `reify-ir/src/geometry/kernel.rs`) are not on it |

Activation: on Leo's approval. Leaves β and χ wait for nothing in this plan; α waits for #12077.

## 9. Seams with other work

| Neighbour | Direction | What crosses | Owner | State |
|---|---|---|---|---|
| The instance plan (`docs/prds/instances-on-the-core.md`) | widens | the geometry member row and the kernel slot; the reader request; placed and handed-down reads; which members are bodies; structure values with geometry; the two sets; the corpus and its one runner | leaves γ, δ (the dev-dependency) and ι edit the instance crate and record what they built in that plan's section 5 | built; its geometry row empty |
| The solve plan (`docs/prds/solve-on-the-core.md`) | produces for | measures and selections with a `DeclaredTolerance`, readable under a trial (υ, #11859; φ, #11860); the realized datums the pose solver takes (`relate_solve.rs`: axes, planes, directions and points, each a measure or a face datum from a selection); an `at auto` that a handed-down body depends on | this PRD owns the kinds and the type; υ and φ own carrying a tolerance into a solve; φ owns the pose solver. Edges: **#11859 onto γ, ζ₁ and κ₂** (and plan 2's compute leaf); **#11860 onto γ, θ, ζ₁ and ζ₂**. Section 11 rewrites both tasks' preconditions | υ, φ pending |
| Solve leaf ρ (#11853) | re-points | the unknowns its sweep lists "blocked, owner #10611" (7 definitions, 23 placements) | a note at decompose re-points each to the plan-1 leaf that builds what it waits for (section 11) | pending |
| Solve leaf β (#11835) | consumes | registration of kinds and of a resource on the instance host (`host/core_calls.rs::OnCore`); the dev-dependency pattern and its fallback (its PRD 15, point 3) | #11835 builds it. α changes what a resource is; whichever lands second adapts the host's call. γ depends on #11835 and α | pending |
| The kernel-interface typed-seam PRD (`docs/prds/v0_6/kernel-interface-typed-seam.md`): #8974 (`GeometryKernel::query` returns `QueryReply`), #8969 (batch query, history, export and topology tessellation leave the flat trait), #8975 to #8978 (the replies the kept selector code parses become typed) | shares files | the kept files ε and θ widen in place, and the trait they share. On 2026-12-16 the design session counted open tasks naming them: `geometry_ops.rs` 117, `topology_selectors.rs` 13, `primitive_attribute_seed.rs` 11, `selector_vocabulary_v2.rs` 11, `reify-ir/src/geometry/kernel.rs` 5, `kernel_calls.rs` 2 | the typed-seam PRD owns `GeometryKernel` and its replies. Plan 1's `SectionKernel` is defined over what it leaves: `query` returns what `GeometryKernel::query` returns, and the other methods go through `kernel_calls`, which #8969 keeps as the call surface. No edge either way (they are pending, waiting on #8751 and #8968); an adapt-second note goes onto #8974 and #8969: whichever of them lands after ε updates `SectionKernel`'s matching method in the same change. #8975 to #8978 need nothing: the section view passes OCCT's own replies through | pending |
| #4829 (drop user labels; the `Named` semantics) | consumes | the label leaf's meaning on a body | #4829 (pending, every dependency done) removes the user-string `Named` semantics and keeps the role-keyword path. **θ depends on #4829**, and carries the meaning main has at θ's commit, so #4829's result wins. If #4829 is held behind #10510 when θ is filed, the edge becomes an adapt-second note on #4829 and θ carries main's meaning | pending |
| The released-once check (#10953; `crates/reify-eval-core/tests/eval_core/released_once/`, skill `.claude/skills/eval-core-released-once/`) | changes | its rule for after a drain, its test that holds finding F1 in place, and every drain of the test bed (5.2 rule 7, D28) | α moves the check and its skill; decision task #12205 carries Leo's ruling R-D | landed 2026-12-17; judged on `drain` until α |
| The session layer (#10551) | produces for | one program per process; store handover; display lists; export sets; meshes; export bytes; `path`; a root for `reify build -o`; the documentation (D19); collection subs not drawn | #10551 owns every surface and writing files | not authored |
| #12077 (engine version at the section) | consumes | the engine name and version, now returned by the resource's make | #12077. α, δ, ε, ζ₁, ζ₂, η, θ and λ depend on it | pending |
| #12076 (the core contains a panic in `content`, `declares`, `steps`) | consumes | containment as a backstop to O17 | #12076; no edge | pending |
| #11889 (debug check of a result given again) | consumes | the kind's judgement of tolerance | #11889 lands first; κ₁ extends it (D16) | pending |
| #12119 | produces for | the look at the first costly kind | μ | pending |
| #6593 (a posed lift double-surfaces, old engine) | answers | on the new engine a lift is not a body (5.8) | #6593 stays held for the old engine; a note records the new engine's answer (section 11) | held |
| Plan 2 (meshing and FEA) | produces for | the program and its resources (workers, children, a fallible make: Q18, Q20); the reader request for a call; `mesh` as plan 2's only tessellation; the kind ids of `brep` and `mesh`, read from the kernel slot through the instance crate's public seam, so plan 2's crate names no OCCT crate; the ordinal-set type in `reify-ir`; `DeclaredTolerance` and E7; selectors and ordinals in the one enumeration; the probe's pattern | plan 2 owns the gmsh worker resource, the FEA worker, the volume mesh, loads (Q14, Q19, Q20) and the compute kind, and keeps reading labels by coordinate on real bodies, in kept code, by Leo's rulings R9 and R10 of `docs/prds/v0_6/support-realization-policy.md`. It copies the two FEA definitions of printer_v01 into the corpus. **Plan 2 depends on α, β, γ, ζ₁, η, θ and κ₂.** Plan 1's χ lands every Part C and Part D bullet for Q1 to Q24; plan 2 lands only FE1 (Example 7's body form) and FE2 (section 9's new passing fault, Q20) | revising in parallel |
| The implicit-body decision task (filed here) | none | Q12, Q13, #10941, #10611 details F.3; a purpose parameter of kind Field (#10611 E.3, second half); Fidget, which stays off the core, with #8411 riding on the task | that task | to file |
| Manifold (#5317, old engine; the bookmark filed here) | none | the boolean fast path on the core | the bookmark | #5317 released, pending |
| Persistent naming, topology selectors, multi-kernel (the G4 contested pairs) | reuses | the kept code runs inside sections, where it lives (D23); the per-build table and handle-keyed values retire | this PRD (ε, θ) | landed on the old engine |
| The old engine (`crates/reify-eval`) | shares | the value-level lowering (D8); the kept naming code, called in place; the moved naming drivers (Q24); β's released arm (Q16) | — | — |

## 10. Boundary scenarios

The overlay marks persistent naming, multi-kernel and FEA as high-stakes seams, so this plan is B + H. Each scenario is a test named `scenario_geo_<id>`, written by the leaf in its last column.

**The core facing a resource.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| K1 | A store handed between cores stays readable | core A makes shapes on the program's OCCT, its store is handed to core B on the same program | B's measure of A's shape answers | α, real OCCT in δ |
| K2 | A held thing is refused on another resource | two toy resources of one type under two ids; a section `_on` the second reads the first's thing | it panics naming both; the second is dead | α |
| K3 | A program outlives its cores | a host keeps an answer, drops the core, builds another | the kept shape is released once, on its resource's thread, when the host lets go; once the program's wait for releases has returned the resource no longer holds it, though the core that made it is gone (rule 7) | α |
| K4 | Dropping the program drops each resource | every answer let go, every core dropped | the program's drop returns after every release and every resource drop (O11) | α; δ for OCCT |
| K5 | A concurrent resource runs up to its number | a toy that is `Concurrent` up to 3, four sections asked | three are in flight at once, the fourth waits; an exclusive toy never has two | α |
| K7 | The engine version is the loaded library's | the OCCT resource | its make returns a version whose major and minor equal the SONAME's | δ |
| K8 | A section leaves nothing behind (O16) | one held shape tessellated coarse, then fine, then coarse | the second coarse mesh has the first's triangle count and face record, not the fine one's (the old in-place path returns the fine one) | η |
| K9 | A kernel error is an outcome | a fillet larger than its edge | a stored failure with a code and no kernel id; the resource lives; the next section answers | ε |
| K10 | The new export path makes no file | a STEP export | the export entry point creates no file (a directory it may write to is unchanged) | λ |
| K11 | A broken resource is reported, not panicked | a toy section reports its resource broken | the node ends `ResourceDead` with the reason; no panic; later sections are refused | α |
| K12 | A cancelled boolean stores nothing | a boolean on the deck's sieve, its request ended mid-build | the section returns early; nothing at the node's path; the resource serves the next section | ε |
| K13 | A make that fails, and a wrong ask, are failures | a toy whose make fails; `exclusive` asked of a `Concurrent` toy; `exclusive` by type with two of that type | a dead resource naming why; a failure naming both; a failure naming the ambiguity; no panic | α |
| K14 | No sub-shape id leaves a section | a realize of a fillet over selected edges, then the store's entries counted | the entries after the section are the entries before plus the held result; the parent's extraction cache is unchanged | ε |

**The kernel kinds facing the core.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| C1 | Equal descriptions share one shape | two pegs whose members have equal `w` | one realize section for their two `brep` nodes; counters show it | ε |
| C2 | Moving a child changes the list, not the child | Example 6 with a parent union and a measure of `self.b.body`, edit `b`'s `at` | the display list changes with no section for it; `b`'s own `brep` and `mesh` are found; the placed node and the union are made again | ζ₁ |
| C3 | Two places give one content (5.4) | one declaration evaluated at two paths, the second after unrelated kernel work | equal descriptions, equal selections, equal measures | γ, θ, ζ₁ |
| C4 | A claim is checked by the re-run | the debug re-run over the geometry corpus, families probed | no claim reported false; realize's re-runs counted as compared | κ₂ |
| C5 | An unprobed family claims nothing | a kind whose section ran an operation of a family not in the table | its result is not deterministic | κ₂ |
| C6 | Heavy work is in sections | a reader that leaves a branch with a measure in it | the measure starts no section unless a demanded path waits on it (one cheap look) | ζ₁ |
| C7 | Under a trial, cold | a measure read through a view | it is handed nothing from last time | ζ₁ |

**The instance layer facing geometry.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| G1 | An empty row is loud and blocks | the test's own setup empties the geometry member row | the instance plan's G1 unchanged: `volume(body)` blocked by the member's `no-kind-supplied` | γ |
| G2 | `self.a.body` is placed | a sub with `at`, and one without | the parent reads the placed node, and the unplaced description itself | γ |
| G3 | A structure value carries its geometry | `tool.body` on a made value | the description, in the frame of the instance that made it | γ |
| G4 | The class flows down | a module `#precision`, a definition with its own, a sub below it, a made instance | each instance's class is its nearest writer's; the made one takes its maker's | γ |
| G5 | A geometry member's children | a geometry member, the kernel slot filled | it declares `brep` and `mesh`; demanding `mesh` realizes then tessellates | η |
| G6 | `RepresentationWithin` only checks | a class too coarse for the bound | violated, naming the `#precision` by ref | η |
| G7 | A body handed down stays put | `sub b : Bracket { mate = self.plate.body } at T`, `Bracket` cutting `mate` from its own block | `b` sees `mate` under the inverse of `T`, so the cut lands where the plate is; a made `Bracket` sees `mate` as given; `mate` is neither drawn nor exported as `b`'s body | γ (description), ζ₁ (the cut's volume) |
| G8 | A member with no kernel answers its description | a host whose kernel slot is empty | a geometry member answers its description; its `brep` and a geometry query answer `no-kind-supplied` naming the kind | γ |

**Geometry facing a consumer.**

| # | Scenario | Given | Then | Leaf |
|---|---|---|---|---|
| S1 | A part name is relative to the shape | a selection by role on a box, the box's size edited | the same role selects the face of the same role, with no kernel number in any value | θ |
| S2 | A split part is a set | a face split by a later cut | the selector answers the set the split made | θ |
| S3 | A mesh's ordinals are the shape's | a realized shape and its mesh | every face ordinal in the mesh's record is below the shape's face count in its per-face record, and every face appears | η |
| S4 | Export holds the export set | Example 6 exported to STEP and read back | two solids, each with the bounding box the measure gives for that placed peg | λ |

An earlier scenario K6 is withdrawn: the core never chooses (5.2 rule 4).

## 11. Tasks filed or changed at decompose

- **Edges:** the close leaf ω as a dependency of the capstone #10552; #11859 onto γ, ζ₁, κ₂; #11860 onto γ, θ, ζ₁, ζ₂; α onto #12077; every leaf that adds an engine-calling kind onto #12077; κ₁ onto #11889; γ onto #11835 and α; θ onto #4829. **The capstone #10552 onto the bookmark for the old engine's other geometry checks** (Q17).
- **Releases:** leaf β carries `metadata.old_core_release` naming `crates/reify-eval/src/lib.rs::value_type_kind_matches`, one arm, and nothing else (Q16). Leaf ε carries `metadata.old_core_release` naming `crates/reify-eval/src/engine_build.rs` and the move of 5.7 only: the six functions, `ParentHandles` with its `impl`, `build_cap_vertex_index_lists` and `try_extract_sweep_cap_vertex_data`, and the import that replaces them (Q24).
- **Preconditions of #11859 and #11860 rewritten**, with Leo's approval, to this design:
  - (a), in both: "does a geometry member still answer the failure `no-kind-supplied` (the instance plan's scenario G1; the word `geometry` absent from `built.toml`)" becomes "is the word `geometry` absent from `crates/reify-eval-instances/tests/corpus/built.toml`, or does the corpus host's kernel slot name no measure kind, so that `volume(body)` answers `no-kind-supplied` naming the query (scenario G8)? A geometry member answers its description on every host, so it is no longer the test." #11860's clause "or can a realized shape not be read under a trial" becomes "or can a measure or a selection not be read under a trial".
  - (b), in #11859: "does a result that is not deterministic (a measured shape, an FEA result) carry no declared tolerance?" becomes "does a measure result, or plan 2's compute result, carry no `DeclaredTolerance` (`crates/reify-ir/src/declared_tolerance.rs`, built by plan 1's ζ₁)?". In #11860: "does a result that is not deterministic (a realized shape, a measurement) carry no declared tolerance?" becomes "does a measure or a selection result carry no `DeclaredTolerance`? A realized shape declares none by design (contract 5.6, E7 of `docs/prds/geometry-on-the-core.md`): the pose part reads the realized datums `relate_solve` takes through measures and selections, which do."
- **New decision task: implicit bodies on OpenVDB** (Q13), #12332. Takes over settling the 18 open implicit-solids leaves (#8391, #8395 to #8411, #7393) and the warnings on their dependents (#8995 and #9157 wait on #8391; #7393 waits on #8395); gate #10941's relationship; #10611 details F.3's text; Q12's ruling for fields; a purpose parameter of kind Field (#10611 E.3, second half); Fidget, which stays off the core, with #8411 riding on this task. It records that OpenVDB cannot free one shape and needs an O11 and O16 audit, since its FFI functions not declared `Result` call `std::terminate` on a C++ exception (`volume_to_mesh_ffi` under tessellate). Edges from the 18 leaves onto it; they stay held behind #10510 until it decides.
- **New bookmark: Manifold on the core** (Q3), #12337. The boolean fast path; #5317 on the old engine; Manifold cannot free one shape yet.
- **New bookmark: the old engine's other geometry checks on the core** (Q17), #12338. GD&T `Conforms` with an explicit `actual`, DFM rules and SDF thickness, kinematic and mechanism-mass checks, containment, `feature()`, `mass_properties`, `split`. It owns a corpus word; `purpose-conforms-is-measured-not-scalar` waits on it (D12). **The capstone #10552 gains an edge onto it.**
- **Filed by leaf μ:** the long-call decision task (Q10).
- **Notes:**
  - onto #10551, section 9's row and D19, Q23's spec sentence, and that collection subs are not drawn or exported, as on the old engine;
  - onto #10552 and #10551: the deletion of the old orchestration at the switch must keep the kept naming and selector modules `reify-eval-geometry` calls (`selector_resolve`, `topology_selectors`, `selector_vocabulary_v2`, `topology_attribute_propagation` with the moved drivers, `primitive_attribute_seed`, `topology_attribute_resolver`, `kernel_attribute_hook`, and the per-family lowering in `geometry_ops/compile/`), as plan 2 says of its compute functions, unless a later task moves them;
  - onto #8974 and #8969: whichever lands after ε updates `SectionKernel` (`crates/reify-ir/src/geometry/kernel.rs`) in the same change;
  - onto #6593: on the new engine a lift is a bare read, not a body, so it neither draws nor exports (plan 1, 5.8); #6593 stays held for the old engine;
  - onto #12119, μ's look (by μ); onto #10611, that its escalation is resumed after both plans are approved, landed and decomposed; onto #11853 (ρ), that the unknowns its sweep lists as "blocked, owner #10611" (7 definitions, 23 placements, on 2026-12-13) are re-pointed to the plan-1 leaves that build what each waits for.
- **Unchanged:** #4136 (re-fires when #10611 closes, Q15); #5800 and #5313 (plan 2's, Q14).

## 12. Decomposition plan

### 12.1 Rules that hold for every leaf

1. **The corpus is the acceptance.** A leaf's signal is the entries that need its word, run in the merge gate, with a real OCCT where the word needs a kernel, in both orders of request. It adds its word to `needs.rs`, `built.toml` and `waiting.toml` in the same change.
2. **Every kernel call is in a section on the OCCT resource.** No kind calls OCCT in its body. A leaf that adds an engine-calling kind depends on #12077.
3. **Nothing in a value, a key or a result names a path, a definition or a kernel number.** Every new kind gets the two-places check of contract 5.4.
4. **The old engine's answers do not change.** No file on the hold list is edited, except β's one arm (Q16) and ε's move (Q24). A change to `reify-kernel-occt` adds an entry point or changes nothing an old-engine path computes; its existing tests pass with no expectation edited, except that a panic site becoming an error changes the tests that expected a panic. A kept file whose kernel bound widens keeps every caller compiling unchanged, through `SectionKernel`'s blanket impl.
5. **A kernel result claims nothing until probed.** Until κ₂ lands, every kernel kind claims not deterministic.
6. **No failure is silent.** Kernel errors are sorted as 5.3 says; a query on a representation that cannot answer it is a coded failure; a form not built answers "not built yet" with its owning task.
7. **A new concept is a new file.** Every failure has a code. A file list names files, never a directory.
8. **No test asserts a wall-clock bound.** Leaf μ's measurement is a note, outside the gate.
9. **A new test that stays on the merge gate is registered in the same change** (`tests/infra/run-all-classification.manifest`, the nextest config), and a leaf runs `python3 scripts/assert-module-scc.py check` before asking for a merge.
10. **An expected answer is never edited to fit the code.** A leaf that believes one is wrong disputes it.
11. **A contract change beyond section 6's wording** is written on the leaf's branch and not merged until Leo approves.
12. **One OCCT per test binary.** A test binary that touches OCCT makes one program, and its tests share it; the O11 test, which drops its program, is a binary of its own. A comparison with the old engine runs `reify check` as a subprocess, never a second OCCT in process.

### 12.2 The leaves

**Phase 0. The core, the value and the contract.**

- **α. Program-owned resources.** (#12293) Section 5.2; E2. Programs; resources added once with an id; a fallible make with a new `ResourceDeath` variant, returning the resource and its engine's name and version (the one source #12077's step reads); `exclusive` unbounded and `Concurrent` opt-in, with failures for a wrong ask and for an ambiguous type; the `_on(id, ...)` forms; a held thing naming its program and resource, and `held.resource()`; a `Release` form for `&R`; no release reported to a core (rule 7, D28): the per-core count of pending releases and `Report::Released` removed, `Core::drain` removed for `run`, and a wait on the program for its resources' releases, with every test that called `drain` moved onto `run` and, where it counts what a kernel holds, that wait; a section reporting its resource broken; a section's cancel flag shareable; `Builder::build()` making a private program and `Core::add_resource` as shorthand onto it; `ResourceReach` and `Core::add_resource_in` removed; the past-the-core count re-pointed at the program; resources that are not kernels and the duty of one with child processes. The instance host's registration is #11835's; whichever of α and #11835 lands second adapts it. The released-once check moves in the same change (`crates/reify-eval-core/tests/eval_core/released_once/`, and its rules inside the snapshot-function walk and the random-sequence test): its rule for after a drain is judged after `run` and the program's wait, for every thing whichever core's section made it; the test that holds finding F1 in place is removed; and its skill, with the two other skills that name `drain` (`eval-core-snapshot-function`, `eval-core-no-extra-work`), is brought in step by `/maintain-formal-verification-skill`. The docs of `Core::trim` and `Core::drain` (`src/host.rs`) and the `drain` passage of `docs/prds/evaluation-core.md` 5.2 lose the promise. Writes E2 on its branch.
  *Files:* `crates/reify-eval-core/src/program.rs` (new), `crates/reify-eval-core/src/resource.rs`, `crates/reify-eval-core/src/job.rs`, `crates/reify-eval-core/src/reach.rs`, `crates/reify-eval-core/src/held.rs`, `crates/reify-eval-core/src/host.rs`, `crates/reify-eval-core/src/builder.rs`, `crates/reify-eval-core/src/cx.rs`, `crates/reify-eval-core/src/section.rs`, `crates/reify-eval-core/src/mailbox.rs`, `crates/reify-eval-core/src/executor.rs`, `crates/reify-eval-core/src/serve/section.rs`, `crates/reify-eval-core/src/rerun.rs`, `crates/reify-eval-core/src/failure.rs`, `crates/reify-eval-core/src/past_core.rs`, `crates/reify-eval-core/src/lib.rs`, `crates/reify-eval-core/tests/eval_core/programs.rs` (new), `crates/reify-eval-core/tests/eval_core/toy.rs`, `crates/reify-eval-core/tests/eval_core/building.rs`, `crates/reify-eval-core/tests/eval_core/past_the_core.rs`, `crates/reify-eval-core/tests/eval_core/seeding.rs`, `crates/reify-eval-core/tests/eval_core/kernels.rs`, `crates/reify-eval-core/tests/resources_waiting_past_their_core/main.rs`, `docs/evaluation-core-contract.md`; for rule 7, the test files that call `drain` (`crates/reify-eval-core/tests/eval_core/adverse_designs/bookkeeping.rs`, `crates/reify-eval-core/tests/eval_core/adverse_designs/from_review.rs`, `crates/reify-eval-core/tests/eval_core/budgets.rs`, `crates/reify-eval-core/tests/eval_core/debug_mode.rs`, `crates/reify-eval-core/tests/eval_core/demand_changes.rs`, `crates/reify-eval-core/tests/eval_core/ending.rs`, `crates/reify-eval-core/tests/eval_core/failures.rs`, `crates/reify-eval-core/tests/eval_core/freshness.rs`, `crates/reify-eval-core/tests/eval_core/inherited_unfinished.rs`, `crates/reify-eval-core/tests/eval_core/joining.rs`, `crates/reify-eval-core/tests/eval_core/kernel_notes.rs`, `crates/reify-eval-core/tests/eval_core/logged.rs`, `crates/reify-eval-core/tests/eval_core/outside.rs`, `crates/reify-eval-core/tests/eval_core/previous.rs`, `crates/reify-eval-core/tests/eval_core/released_once/bookkeeping.rs`, `crates/reify-eval-core/tests/eval_core/released_once/dead.rs`, `crates/reify-eval-core/tests/eval_core/released_once/holders.rs`, `crates/reify-eval-core/tests/eval_core/released_once/in_flight.rs`, `crates/reify-eval-core/tests/eval_core/released_once/past_core.rs`, `crates/reify-eval-core/tests/eval_core/released_once/reach.rs`, `crates/reify-eval-core/tests/eval_core/released_once/shown_to_fail.rs`, `crates/reify-eval-core/tests/eval_core/released_once/two_resources.rs`, `crates/reify-eval-core/tests/eval_core/reordered_reads.rs`, `crates/reify-eval-core/tests/eval_core/sections.rs`, `crates/reify-eval-kind-checks/src/one_per_request.rs`, `crates/reify-eval-core/tests/eval_core/sequences/order.rs`, `crates/reify-eval-core/tests/eval_core/sequences/session.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/driver.rs`, `crates/reify-eval-core/tests/eval_core/snapshots.rs`, `crates/reify-eval-core/tests/eval_core/store_budget.rs`, `crates/reify-eval-core/tests/eval_core/store_validity/probe.rs`, `crates/reify-eval-core/tests/eval_core/trimming.rs`, `crates/reify-eval-core/tests/eval_core/views.rs`), those that name it as a move or in a rule (`crates/reify-eval-core/tests/eval_core/released_once/breached.rs`, `crates/reify-eval-core/tests/eval_core/released_once/flight.rs`, `crates/reify-eval-core/tests/eval_core/released_once/gate.rs`, `crates/reify-eval-core/tests/eval_core/released_once/held_by.rs`, `crates/reify-eval-core/tests/eval_core/released_once/ledger.rs`, `crates/reify-eval-core/tests/eval_core/released_once/reached.rs`, `crates/reify-eval-core/tests/eval_core/released_once/rules.rs`, `crates/reify-eval-core/tests/eval_core/sequences/case.rs`, `crates/reify-eval-core/tests/eval_core/sequences/generator.rs`, `crates/reify-eval-core/tests/eval_core/sequences/mismatch.rs`, `crates/reify-eval-core/tests/eval_core/sequences/released.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/gate.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/moves.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/reached.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/released.rs`, `crates/reify-eval-core/tests/eval_core/snapshot_function/sessions.rs`, `crates/reify-eval-core/tests/eval_core/trim_kinds.rs`), `docs/prds/evaluation-core.md`, `.claude/skills/eval-core-released-once/SKILL.md`, `.claude/skills/eval-core-snapshot-function/SKILL.md` and `.claude/skills/eval-core-no-extra-work/SKILL.md`; and the coverage record (`.claude/skills/*/coverage.toml`) of each skill that lists a file above, whose gate (`tests/infra/test_skill_coverage_records.sh`) fails on any change to a listed file, a comment included, until that skill's check is confirmed again.
  *Signal (intermediate, unlocks γ and δ; and plan 2's worker resources):* `cargo test -p reify-eval-core` runs scenarios K1 to K5, K11 and K13 by name; every existing test, the `exclusive` calls with foreign types and the trybuild `.stderr` pins pass unchanged, except the reach tests and the second-resource pin, which are rewritten, and the tests that called `drain`, which call `run` and, where they count what a kernel holds, the program's wait for releases (5.2 rule 7); the released-once check (`released_once::`) passes with its rule for after a drain judged after that wait, for every thing whichever core's section made it.
  *G6:* K5 asserts a count of three, the toy's own declared number.
  *Prereqs:* #12077.

- **β. The geometry description value.** (#12294) Section 5.4; D1. The description and selector types in `reify-ir`; `Value::Geometry`, with arms in the kept exhaustive matches and the one arm Leo released (Q16); the geometry builtins' names moved to `reify-builtins` (not their parameter order; 12.4 β); the evaluator building a description, chosen by the call's compiled result type, in the instance adapter's mode only.
  *Files:* `crates/reify-ir/src/value/geometry_description.rs` (new), `crates/reify-ir/src/value/mod.rs`, `crates/reify-ir/src/value/value_type.rs`, `crates/reify-ir/src/value/value_type/tests.rs`, `crates/reify-ir/src/value/compare.rs`, `crates/reify-ir/src/value/display.rs`, `crates/reify-ir/src/value_deep.rs`, `crates/reify-builtins/src/geometry_names.rs` (new), `crates/reify-builtins/src/lib.rs`, `crates/reify-compiler/src/builtin_families.rs`, `crates/reify-expr/Cargo.toml`, `crates/reify-expr/src/geometry_description.rs` (new), `crates/reify-expr/src/lib.rs`, `crates/reify-eval/src/realized_world.rs`, `crates/reify-eval/src/lib.rs` (held; one arm of `value_type_kind_matches` only, Q16).
  *Signal (intermediate, unlocks γ, ε, θ):* tests in `reify-ir` and `reify-expr`: the description of `box(40mm, 40mm, 5mm)` evaluated in two definitions of different names has one content; changing any argument, operand or transform changes it; `union` of two solids gives a boolean and `union` of two selectors a composition; the old engine's `reify check` on every tracked `.ri` gives the diagnostics it gave before.
  *G6:* asserts no number.
  *Prereqs:* none. The release (Q16) is stamped at decompose.

- **χ. The contract says what Leo ruled.** (#12295) E1, E3, E5, E6 and E8, through the merge queue. E6 is every Part C and Part D bullet for Q1 to Q24 of both plans. Rebases on any branch that appends to the amendment log (#12077, #12076).
  *Files:* `docs/evaluation-core-contract.md`.
  *Signal:* the amended sentences on main; `crates/reify-eval-core`'s compiled checks of the contract pass.
  *Prereqs:* none.

**Phase 1. The instance seam and the resource.**

- **γ. Geometry in the instance layer.** (#12296) Section 5.5; D3, D9, D10, D11, D26. The geometry member row, always registered, and the kernel slot, each kernel kind registering its own id; the one new `PendingReader` request for a call answered by a child kind, declaring a child only when every argument is answered and defined; operands read before a call is refused; placed reads (Q5) and a body handed down (Q22); which members are bodies; a structure value carrying a geometry parameter; the tolerance class, with `#precision` carried in the second output; a geometry `let` in a purpose's body; the comment on form (g) of `sub_placement_spec_example.ri`; registration through #11835's host call as α changed what a resource is; the runner setting that empties the geometry member row, used by G1 and the two entries of 5.14. Word `geometry-value`.
  *Files:* `crates/reify-expr/src/reader.rs`, `crates/reify-expr/src/lib.rs`, `crates/reify-eval-instances/src/member_kinds.rs`, `crates/reify-eval-instances/src/geometry_member.rs` (new), `crates/reify-eval-instances/src/placed_read.rs` (new), `crates/reify-eval-instances/src/handed_down.rs` (new), `crates/reify-eval-instances/src/bodies.rs` (new), `crates/reify-eval-instances/src/tolerance_class.rs` (new), `crates/reify-eval-instances/src/adapter/unbuilt.rs`, `crates/reify-eval-instances/src/adapter/reader.rs`, `crates/reify-eval-instances/src/adapter/rounds.rs`, `crates/reify-eval-instances/src/as_value.rs`, `crates/reify-eval-instances/src/declarations.rs`, `crates/reify-eval-instances/src/kind_ids.rs`, `crates/reify-eval-instances/src/host/core_calls.rs`, `crates/reify-eval-source/src/module_context.rs`, `crates/reify-eval-source/src/precision.rs` (new), `crates/reify-eval-source/src/member_kind.rs`, `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/plan.rs`, `crates/reify-eval-instances/tests/corpus_runner/host_scenarios.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs` (new), `crates/reify-eval-instances/tests/corpus/other/unsupplied-member-kind-fails-others-answered.toml`, `crates/reify-eval-instances/tests/corpus/solve-left-out/counting-constraint-that-fails-blocks-the-solve.toml`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`, `crates/reify-syntax/tests/fixtures/sub_placement_spec_example.ri`, `docs/prds/instances-on-the-core.md`.
  *Signal:* corpus entries with the word `geometry-value` pass: a placed read and an unplaced read (G2); `tool.body` on a made value (G3); the class inherited, overridden and taken by a made instance (G4); two definitions of different names with one description (C3); the Bracket of Q22, whose `mate` is the plate's description under the inverse of `T` (G7, its description rows); which members are bodies, including `let g = self.a.body` and `param b : Solid = a` as not bodies. Scenarios G1 (the row emptied in its setup) and G8 pass, and so does the entry `other/unsupplied-member-kind-fails-others-answered` with its expectations unchanged.
  *G6:* asserts descriptions by printed form and equality; no number.
  *Prereqs:* β, α, #11835. γ is the one leaf that depends on #11835 directly; every later leaf depends on it through γ.

- **δ. The OCCT resource type, the crate and the runner's dev-dependency.** (#12297) Section 5.3; L4, L6, L7, L9, D7, D13, D14, D24. Registers `reify-eval-geometry` (engine stratum); adds the instance crate's dev-dependency on it; adds both crates to `scripts/occt-touching-crates.txt` and regenerates the nextest config; pays the full gate. The OCCT resource on a program, exclusive, its make fallible; `OcctShape`; the uncached fresh-id extraction and `indices_of`'s read of a fresh id's ordinal; the panics made errors; out of memory told apart in both fault kinds; the errors sorted; the run-time version returned by make, `None` refused, and the corrected constant; one per process; the tessellate-a-copy, volume-through-the-copy, STEP-schema-restoring, in-memory and fixed-timestamp STEP entry points; the O11 test in a binary of its own.
  *Files:* `Cargo.toml`, `Cargo.lock`, `scripts/crate-strata.json`, `scripts/occt-touching-crates.txt`, `scripts/gen-nextest-config.sh`, `.config/nextest.toml`, `crates/workspace-feature-union/Cargo.toml`, `crates/reify-eval-instances/Cargo.toml`, `crates/reify-eval-geometry/Cargo.toml` (new), `crates/reify-eval-geometry/src/lib.rs` (new), `crates/reify-eval-geometry/src/occt.rs` (new), `crates/reify-eval-geometry/src/occt_shape.rs` (new), `crates/reify-eval-geometry/src/kernel_errors.rs` (new), `crates/reify-eval-geometry/tests/occt_resource_drop/main.rs` (new), `crates/reify-kernel-occt/src/shape_store.rs`, `crates/reify-kernel-occt/src/lib.rs`, `crates/reify-kernel-occt/src/ffi.rs`, `crates/reify-kernel-occt/src/ffi_fault.rs`, `crates/reify-kernel-occt/src/register.rs`, `crates/reify-kernel-occt/src/step_document.rs`, `crates/reify-kernel-occt/src/topological_weld.rs`, `crates/reify-kernel-occt/cpp/occt_common.h`, `crates/reify-kernel-occt/cpp/occt_wrapper.cpp`, `crates/reify-kernel-occt/cpp/occt_wrapper.h`, `crates/reify-kernel-occt/cpp/step_io.cpp`.
  *Signal (intermediate, unlocks ε, η, λ, and plan 2):* the O11 test `occt_resource_is_dropped_with_its_program_after_every_thing_is_let_go` passes on real OCCT in its own binary, having made things through primitives, booleans, the uncached extraction twice, tessellation, STEP export and import; scenario K7; the existing tests of `reify-kernel-occt` pass; `tests/infra/test_occt_gated_scope.sh` and the workspace feature-union check pass with the dev-dependency, or the leaf escalates as #11835's PRD 15 point 3 says.
  *G6:* K7 compares two readings of the version, not a written number.
  *Prereqs:* α, #12077.

**Phase 2. The kernel kinds.**

- **ε. The realize kind, and the move of the naming drivers.** (#12298) Sections 5.6, 5.7; D4, D8, D15; Q24. First, the move: the six functions and the private items only they use, out of held `engine_build.rs` into kept `topology_attribute_propagation.rs`, `engine_build.rs` importing them, with no change in behaviour (released by name, section 11). Then: one node per operation that has operands; the value-level lowering in `reify-ir`, called by both engines; the controlled execute with an `OpControl` tied to the section's cancel and progress; the section view, the section-local table, the kept code run inside it where it lives, and the per-face record by ordinal and position; `SectionKernel` and its blanket impl, and the kernel bound of `seed_primitive_attributes`, `seed_primitive_attributes_for_handle`, the moved drivers and `kernel_calls::extract_*` widened in place to a generic `<K: SectionKernel + ?Sized>`; the fingerprint; the size estimate; claims nothing; registers its id. The first costly kind.
  *Files:* `crates/reify-eval/src/engine_build.rs` (held; the move only, Q24), `crates/reify-eval/src/topology_attribute_propagation.rs`, `crates/reify-eval/src/primitive_attribute_seed.rs`, `crates/reify-eval/src/geometry_ops/compile/primitive.rs`, `crates/reify-eval/src/geometry_ops/compile/modify.rs`, `crates/reify-eval/src/geometry_ops/compile/transform.rs`, `crates/reify-eval/src/geometry_ops/compile/pattern.rs`, `crates/reify-eval/src/geometry_ops/compile/sweep.rs`, `crates/reify-eval/src/geometry_ops/compile/curve.rs`, `crates/reify-eval/src/geometry_ops/compile/profile.rs` (D8: each per-family function calls the moved core), `crates/reify-ir/Cargo.toml` (the lowering reads `reify-builtins`), `crates/reify-ir/src/geometry/lowering.rs` (new), `crates/reify-ir/src/geometry/kernel.rs`, `crates/reify-ir/src/kernel_calls.rs`, `crates/reify-ir/src/op_control.rs`, `crates/reify-eval-geometry/Cargo.toml` (the dependency on `reify-eval`), `crates/reify-eval-geometry/src/realize.rs` (new), `crates/reify-eval-geometry/src/section_view.rs` (new), `crates/reify-eval-geometry/src/face_record.rs` (new), `crates/reify-eval-geometry/src/cancel_control.rs` (new), `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`.
  *Signal (intermediate, unlocks ζ₁, η, θ, λ, μ):* scenarios C1, K9, K12 and K14 run in the corpus runner with real OCCT; every test in `crates/reify-eval/src/engine_build/` and every other old-engine test pass unedited; each family's exhaustive `compile_<family>` match still dispatches every kind; `python3 scripts/assert-crate-strata.py` and the feature-union check pass with the new dependency.
  *G6:* C1 follows from the storage rule and D4; K12 rests on OCCT's existing cancel polls; K14 counts store entries, which `ShapeStore` exposes (`OcctKernel::shape_count`).
  *Prereqs:* γ, δ, #12077.

- **ζ₁. The measure kinds of plan scope, and the declared tolerance.** (#12299) Section 5.12; D25; E7. `volume`, `area`, `centroid`, `bounding_box`, `distance`, `center_of_mass`, `moment_of_inertia`, each registering its id and carrying its `DeclaredTolerance`; the type in `reify-ir`; the waiting entries; the bookmark's `Need` row. Writes E7 on its branch. Word `geometry`.
  *Files:* `crates/reify-ir/src/declared_tolerance.rs` (new), `crates/reify-ir/src/lib.rs`, `crates/reify-eval-geometry/src/measure.rs` (new; one further new file per query, named by the leaf), `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`, `crates/reify-eval-instances/tests/corpus/waiting-on-geometry/constraint-verdicts-including-geometry-measure.toml`, `crates/reify-eval-instances/tests/corpus/waiting-on-geometry/purpose-evaluates-geometry-queries.toml`, `crates/reify-eval-instances/tests/corpus/waiting-on-geometry/purpose-conforms-is-measured-not-scalar.toml`, `docs/evaluation-core-contract.md`.
  *Signal:* `constraint-verdicts-including-geometry-measure` passes (both satisfied; volume 8000 mm³); `purpose-evaluates-geometry-queries` passes with its open rows answered per D11; a new entry for contract Example 6 gives `total_vol` 10000 mm³ and `volume(union(self.a.body, self.b.body))` 10000 mm³; the Bracket of Q22 gives the volume the cut leaves where the plate is (G7); scenarios C2, C3 (measures), C6 and C7; `purpose-conforms-is-measured-not-scalar` waits on the bookmark, named.
  *G6:* 8000 mm³ = 40 × 40 × 5; 10000 mm³ = 2000 + 8000, the pegs disjoint 50 mm apart in either box convention (E3). G7's volume is the leaf's own traced arithmetic on its entry.
  *Prereqs:* ε, #12077.

- **ζ₂. The remaining queries.** (#12300) Section 5.12. Each a measure with its `DeclaredTolerance`, the datum queries (`normal`, `closest_point` and the rest) declaring one bound per component kind. Word `geometry-query`.
  *Files:* `crates/reify-eval-geometry/src/measure.rs` (one further new file per query, named by the leaf), `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* one corpus entry per query passes, each with the analytic answer of `docs/prds/v0_3/kernel-geometry-queries.md` §1, §2 and §8.2, traced by the leaf.
  *G6:* the leaf traces each oracle on its configuration before writing it, and disputes any it cannot trace.
  *Prereqs:* ζ₁, θ.

- **η. Tessellate, and the purpose check.** (#12301) Sections 5.6, 5.11; D5. The mesh at a tolerance on a copy, as a `TessellatedBody` in the one enumeration; `RepresentationWithin` naming the setting by ref; registers its id. Word `mesh`.
  *Files:* `crates/reify-eval-geometry/src/tessellate.rs` (new), `crates/reify-eval-geometry/src/representation_within.rs` (new), `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* scenario K8 (coarse, fine, coarse on one held shape); scenario S3; a corpus entry where `RepresentationWithin` is violated and names the `#precision`; scenarios G5 and G6.
  *G6:* K8 compares two meshes of one held shape at one tolerance, the copy leaving the shape with no triangulation, and the fine mesh's count differs from the coarse one's on the fixtures the existing ordering test uses.
  *Prereqs:* ε, #12077.

- **θ. Parts of a shape.** (#12302) Section 5.7; D22. The select kind and the ordinal-set type in `reify-ir`; an operation over a selector resolving it in its own section through the section view; role, local index, modification history and provenance by position; a split part as a set; the label leaf and the ad-hoc `@face`/`@edge` forms with the meaning main has at θ's commit; `split` as "not built yet" naming the bookmark; the kernel bound of `selector_resolve::resolve`, `resolve_with_attributes` and the generic selector functions they call widened in place to `<K: SectionKernel + ?Sized>`, every existing caller unchanged. Word `selector`.
  *Files:* `crates/reify-ir/src/geometry/ordinal_set.rs` (new), `crates/reify-eval-geometry/src/select.rs` (new), `crates/reify-eval-geometry/src/face_record.rs`, `crates/reify-eval-geometry/src/section_view.rs`, `crates/reify-eval/src/selector_resolve.rs`, `crates/reify-eval/src/topology_selectors.rs`, `crates/reify-eval/src/selector_vocabulary_v2.rs`, `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* corpus entries pass: a fillet over `edges_parallel_to` (the litter-tray idiom) realizes; `faces_by_normal` on a box selects one face with its role; a provenance selector names the operation by position; `@face("top")` on a cylinder selects its top cap; `face(b, "root")` on a body selects nothing, with the coded warning; `split` answers "not built yet" naming the bookmark; scenarios S1, S2 and C3 (selections).
  *G6:* the box and cylinder entries assert sets of one face, a box having one face per outward normal and a cylinder one top cap; `root` is no role keyword, so it selects nothing on a body before and after #4829. No measured number.
  *Prereqs:* ε, #4829, #12077.

- **ι. The display list and the export set.** (#12303) Section 5.8. No kernel. Word `display`.
  *Files:* `crates/reify-eval-instances/src/display_list.rs` (new), `crates/reify-eval-instances/src/export_set.rs` (new), `crates/reify-eval-instances/src/instance.rs`, `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* corpus entries with display and export-set rows pass: Example 6; an `aux let` listed hidden; a definition with `let a`, `let b` and `let r = union(a, b)` exporting `r` alone; a definition whose last body is `aux` exporting nothing of its own; a lift `let lifted = self.leaf.body` neither drawn nor exported; a collection sub contributing to neither set; an `Output`'s `subject` not drawn as its instance's body.
  *G6:* asserts lists; no number.
  *Prereqs:* γ.

- **λ. Export.** (#12304) Section 5.9; D14, D20. Bytes from an occurrence's `subject` or a root's export set; STEP through `WriteStream`; each `Output` parameter, `format` included, honoured or declared ignored with owner; STL at `resolution`, 3MF at the class, each through its own tessellate child. Word `export`.
  *Files:* `crates/reify-eval-geometry/src/export.rs` (new), `crates/reify-eval-instances/src/output_export.rs` (new), `crates/reify-eval-instances/tests/corpus_runner/needs.rs`, `crates/reify-eval-instances/tests/corpus_runner/geometry_host.rs`, `crates/reify-eval-instances/tests/corpus/built.toml`, `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* scenario S4; an STL export's triangle count equals the sum of its meshes', made at `resolution`; the STEP bytes carry no time of day; K10.
  *G6:* S4 compares two measurements of one shape; the triangle equality holds because STL is written from those meshes.
  *Prereqs:* ι, η, ε, #12077.

**Phase 3. Repeatability.**

- **κ₁. The kind's comparison method.** (#12305) Section 5.10; E4; D15, D16. `Kind::compare` with four answers, extending #11889's judgement; its erased form; the instance crate's `core_seam`; the re-run's use of it and its counter; realize's fingerprint comparison. Writes E4 on its branch.
  *Files:* `crates/reify-eval-core/src/kind.rs`, `crates/reify-eval-core/src/erased_kind.rs`, `crates/reify-eval-core/src/rerun.rs`, `crates/reify-eval-core/src/counters.rs`, `crates/reify-eval-core/tests/eval_core/determinism.rs`, `crates/reify-eval-instances/src/core_seam.rs`, `crates/reify-eval-geometry/src/realize.rs`, `docs/evaluation-core-contract.md`.
  *Signal:* in `reify-eval-core`, a toy kind not hashed by value that claims deterministic and whose re-run differs is reported false through its `compare`; one within its tolerance is not; one that cannot compare is counted.
  *G6:* asserts no number.
  *Prereqs:* ε, #11889.

- **κ₂. The OCCT repeatability probe.** (#12306) Section 5.10. The per-family probe in fresh processes and both orders; the table's one home and its version check; the kinds' claims read it.
  *Files:* `crates/reify-eval-geometry/probed-families.toml` (new), `crates/reify-eval-geometry/src/probed.rs` (new), `crates/reify-eval-geometry/tests/repeatability_probe.rs` (new), `crates/reify-eval-geometry/src/bin/probe_worker.rs` (new), `docs/notes/occt-repeatability.md` (new).
  *Signal:* the committed table and note give each family's verdict at the loaded OCCT version; the version check passes; scenarios C4 and C5.
  *G6:* the leaf asserts only what its probe observes.
  *Prereqs:* κ₁, ζ₁, η, θ, λ.

**Phase 4. The measurement and the consumer.**

- **μ. How long a background OCCT call holds up urgent work.** (#12307) Section 5.13; Q10, L3. A harness on the new core over `designs/litter_tray/top_deck.ri`, including the time a cancel of the background boolean takes; the committed note; the decision task, with D13's fact; the note on #12119.
  *Files:* `crates/reify-eval-geometry/examples/long_call.rs` (new), `docs/notes/geometry-long-call-measurement.md` (new).
  *Signal:* the committed note with the waits and cancel times measured at several sieve sizes and the core's counters; the decision task filed and cited in it; the note on #12119.
  *G6:* no number is asserted in a test; the numbers are dated measurements in the note.
  *Prereqs:* ε, η, θ, ι, ζ₁.

- **ν. End to end.** (#12308) Section 5.14. Contract Examples 2 and 6 as entries; every entry waiting on plan 1's words passes; the litter-tray bottom deck on the new core.
  *Files:* `crates/reify-eval-geometry/tests/litter_tray_bottom_deck.rs` (new), `crates/reify-eval-instances/tests/corpus/waiting.toml`.
  *Signal:* the test loads `designs/litter_tray/bottom_deck.ri` on the new core and: each constraint's verdict equals the verdict `reify check` prints on the old engine, run as a subprocess at the leaf's commit; the display list draws `geometry`, lists the `aux` lets hidden, and does not draw `display`'s `subject` again; the `geometry` member tessellates; the root's export set is `geometry` alone, and its STEP reads back as one solid whose volume equals the measure's within its declared tolerance. No entry waits on #10611 in `waiting.toml`.
  *G6:* "one solid": `geometry` is a parameter whose default is a geometry call, so a body (5.5), and the deck's last body in declaration order, after the `aux` lets, and not `aux` itself, so the final body the old rule picks (5.8). Every other assertion is a relation between two answers computed at the leaf's commit.
  *Prereqs:* ζ₁, ζ₂, η, θ, ι, λ, κ₂.

- **ω. Close.** (#12309) The terminal stamp of this PRD and its manifest, as the project's rule for a PRD's close requires.
  *Signal:* the committed header.
  *Prereqs:* every other leaf. Wired as a dependency of the capstone #10552.

### 12.3 Order

β and χ start at once; α waits for #12077. γ follows β, α and #11835; δ follows α. ι follows γ. ε follows γ and δ. After ε: ζ₁, η and θ (θ also after #4829). Every word leaf (γ, ι, ζ₁, ζ₂, η, θ, λ) edits the runner's shared files (`needs.rs`, `geometry_host.rs`, `built.toml`, `waiting.toml`); those that can run at once (ι beside ε; ζ₁, η and θ after ε) serialise on them by the orchestrator's file locks, with no edge between them. ζ₂ follows ζ₁ and θ; λ follows ι, η and ε. κ₁ follows ε and #11889; κ₂ follows κ₁, ζ₁, η, θ and λ. μ follows ε, η, θ, ι and ζ₁. ν follows ζ₂, λ and κ₂. ω is last.

The longest chain after #12077: α, γ (or δ), ε, η, λ, κ₂, ν, seven leaves; γ also waits on #11835, θ on #4829. Plan 2 depends on α, β, γ, ζ₁, η, θ and κ₂.


### 12.4 What the decomposition changed

Filed on 2026-12-17 by an agent team (session team-reify-10611-1785914): three seats checked every leaf against main, a critic read the assembled tasks, and Leo ruled what was theirs to rule. Where a task differs from the text above, this section says so, and the task is right. Nothing here changes an expected answer.

- **Rulings Leo made at decompose (2026-12-17).** Provenance selectors go to the bookmark of the old engine's other geometry checks ("Provenance to the bookmark (Recommended)"): θ answers "not built yet" for `created_by_feature` and `split_by_feature`. Task #4829 is released from the old-core hold whole ("Release it whole; θ waits on it (Recommended)"), after Leo's statement that the hold exists to avoid throwaway work and that every old-core edit serving the new core and an early switch is released; θ keeps its edge onto it. A selector `closest_vertex(body, point)` is filed after θ ("File it, after θ (Recommended)").
- **Edges changed.** γ no longer depends on α (no clause of its signal uses a resource; the edge put #12077's ruling in front of γ, ι, ε and plan 2). New: λ on ζ₁ (S4 reads `bounding_box`; C2's display and mesh clauses move to λ), κ₂ on ζ₂ (every query kind is probed), μ on #11515 (the look #12119 asks for needs the Drop rule). #11835 had already landed when the batch was filed, so α adapts the instance host's registration.
- **One host.** `solving.rs::solving_host_and_kinds` stays the corpus runner's one host; `geometry_host.rs` holds the function that fills the kernel slot and adds the program's OCCT, and `solving_host_and_kinds` calls it. Word leaves of both plans list both files; the orchestrator's file locks serialise them.
- **Scenario tests** are named `scenario_geo_<id>` with the id in lower case (`scenario_geo_k1`); the manifest's checks look for them anywhere under `crates/`.

By leaf (each also in that task's text):

- **α** (#12293):
  - Standing checks: α's edits are listed in the coverage records of several skills (`.claude/skills/*/coverage.toml`). `tests/infra/test_skill_coverage_records.sh` reds the merge gate, naming each skill whose record lists a changed file, until that record is re-confirmed. Re-confirm each in the same change, per each SKILL.md's section on an intended change (#11889 hit this).
  - #11835 had already landed when this task was filed, so α is the one that adapts the instance host's registration (`crates/reify-eval-instances/src/host/core_calls.rs`) to programs.
  - `Core::add_resource`, the shorthand, keeps the signature #12077 lands, so #12077's callers and tests do not change again.
  - The concurrency limit of a `Concurrent` resource is given per resource when it is added (or returned by its make), not fixed by the type: plan 2's FEA worker and gmsh pool take N from a host setting. K5 adds the toy with limit 3.
  - The trybuild pin `tests/must_not_compile/async_closure_section.stderr` quotes `Cx::exclusive`'s where-clause line; keep that line's text, and do not let a new `concurrent`/`_on` method take over that diagnostic.
- **β** (#12294):
  - Signal clause "the old engine's `reify check` on every tracked `.ri` gives the diagnostics it gave before" is replaced by: the compiler's and the old engine's existing tests pass with no expectation edited (`cargo test -p reify-compiler -p reify-eval`; the exhaustive-match arm below is the one edit); no tree-wide `reify check` harness exists.
  - `crates/reify-eval/tests/harness_milestone_integration/m8_m11_regression_checkpoint.rs::assert_all_value_variants_listed` is an exhaustive `Value` match (not held): add the arm. `reify-ir/src/kernel_validation.rs::value_variant_name` has a wildcard; give the new variant a named arm.
  - 2026-12-17, esc-12294-3 (Leo: "Repoint the check"): the description lives in `crates/reify-ir/src/value/geometry_description.rs`, not `geometry/description.rs`. reify-ir's `geometry` module imports `value` (`geometry/kernel.rs`, `geometry/op.rs`), and a description holds `Value`s while `Value::Geometry` holds a description, so under `geometry` it would grow the module SCC {expr, value} to {expr, geometry, value} (`scripts/assert-module-scc.py check`, INV-ARCH-1). The delivered check `description-module` names the new path. `geometry/ordinal_set.rs` stays where 5.1 puts it: the ordinal set is the select kind's `Out`, not a `Value`, and nothing in `value` or `expr` names it, so it does not grow that SCC.
  - 2026-12-18, premise corrected at planning: the names' move reaches past `reify-builtins` and `builtin_families.rs`. PDOCCOVER's omission census read `*_NAMES` registries from `builtin_families.rs` alone, so it now reads `crates/reify-builtins/src/geometry_names.rs` too, and its existence oracle reads `crates/reify-builtins/src/*.rs` (`crates/reify-audit/src/pdoccover.rs` and its tests; the verify pipeline's derived copy in `scripts/reify_verify/selection.py`, a verify-pipeline file). The 4-argument kinematic `sweep(mechanism, joint, range, steps)` is a live builtin typed like a geometry call, so its arity rule `is_kinematic_sweep` moves beside the names and the compiler's two copies (`geometry.rs`, `conformance/joint_bound.rs`) call it. Only `GEOMETRY_FUNCTION_NAMES` and `SELECTOR_COMPOSITION_NAMES` move; selector leaves are recognised by compiled type.
  - 2026-12-18, premise corrected at planning: no parameter-order table moves (5.1 and 5.4 amended). A geometry builtin's call compiles to a positional `FunctionCall` whose arguments the compiler binds in parameter order, so a description's inputs are in that order already. `reify-ir` cannot read `reify-builtins`: `scripts/assert-crate-dag.sh` check B3 allows `reify-ir` only `reify-core` and `reify-ast`. A leaf that needs parameter names (ε's lowering) gets them in a crate that can read them; ε's listed `crates/reify-ir/Cargo.toml` edit (the lowering reading `reify-builtins`) would red B3 as written.
- **χ** (#12295):
  - Signal: each passage E1, E3, E5, E6 and E8 replace is absent from the contract on main after the merge and each new passage present (checked by grep), with one amendment-log row per Part A change. (No compiled check reads the contract, so the PRD's second clause could not fail.)
- **γ** (#12296):
  - Dependency on plan 1's α removed at decompose: no clause of γ's signal uses a resource or a program, and the edge put #12077's pending ruling in front of γ, ι, ε and plan 2. γ registers through #11835's host call as it stands; whichever of α and γ lands second adapts the registration.
  - One host. `solving.rs::solving_host_and_kinds` stays the one host every entry runs on; the new `geometry_host.rs` holds the function that fills the kernel slot (and, from ε, adds the program's OCCT), and `solving_host_and_kinds` calls it. Every geometry and compute word leaf of both plans lists both files.
  - Add to the signal: `face(b, "root")` and `vertex(b, "tip")` answer a selector value over `b`'s description on a host whose kernel slot is empty (plan 2's box-form FEA leaves rely on it). `ResolveSelector`, `single(selector)` and the ad-hoc selector stay refused by the census until θ routes them; never let a resolved selector pass through unresolved.
  - The 0.1 mm default tolerance class is defined in γ's own crate, not read from the private constant in held `engine_build.rs`; the value has two homes until the switch, said in the code with a cite of #10551.
  - γ writes the comment on form (g) of `sub_placement_spec_example.ri` (PRD 5.5 says it exists; it does not yet).
  - Name every corpus entry file you add; the runner binary's `main.rs` declares any new runner module.
- **δ** (#12297):
  - Signal's last clause becomes: "... pass with the dev-dependency, or the leaf escalates at once; it does not build #11835's fallback (PRD 5.1 refuses it)."
  - K1's real-OCCT half moves to ζ₁ (core B measures the `brep` core A made): δ has no kernel kind.
  - Correcting `OCCT_KERNEL_VERSION` changes an old-engine answer (`engine_admin.rs::kernel_pin_diagnostics` for a `reify.toml` that pins occt; none is tracked). It is rule 4's second named exception, beside the panic sites. Derive it from the run-time version the C++ wrapper reports (or the existing `occt_soname()` record of `build.rs`), never a second parse and never a hand-written "7.8.1".
  - `ShapeStore::indices_of(.., None, ..)` mints and caches the parent's sub-shapes before looking at the selection (`history.rs`'s asymmetric chamfer over all edges): the new path avoids it or answers `None` without touching the cache.
  - A new crate's own `Cargo.toml` depends on `workspace-feature-union` and `python3 scripts/workspace-feature-union.py check` passes; the union manifest is edited only if `generate` rewrites it, so it is not in metadata.files.
- **ε** (#12298):
  - Within one section the view extracts each (parent, kind) once and answers every later `extract_*` of it with the same fresh ids, releasing them all at the section's edge. The kept naming code depends on a parent's extraction being idempotent (`reify-kernel-occt/src/lib.rs` doc of `extract_edges`; `selector_vocabulary_v2.rs` matches a face by identity; `populate_local_feature_op` re-extracts after seeding). K14 then holds with a fillet whose propagation re-extracts.
  - K9 and K14 fillet over ALL edges (`fillet(b, r)`), which needs only `kernel_calls::extract_edges` (ε widens it). The selected-edge case is θ's, which widens `selector_resolve`.
  - K12's cancel is triggered on the section's first progress report (OCCT's boolean progress port), never after a sleep; use a sieve fixture big enough to poll, not the whole deck.
- **ζ₁** (#12299):
  - C2 is split: ζ₁ keeps "the placed node and the union are made again; `b`'s `brep` is found". The display-list and `mesh` clauses go to λ, which follows ι, η and ζ₁.
  - C6 is asserted on a fresh evaluation, where an untaken branch declares no child. The case after an edit rests on the one-cheap-look rule (#11515) and is μ's, which depends on #11515 and counts sections.
  - C7 asserts something that can fail: the measure's result under a trial equals a cold core's result, with no `previous` read recorded.
  - K1's real-OCCT half is here: core B of the same program measures the `brep` core A made.
  - The Example 6 entry is created by ι (it needs no kernel); ζ₁, which now depends on ι, adds its measure rows to that file. The union stays an inline call (`let u = volume(union(self.a.body, self.b.body))`), never a geometry `let`, which would make it a body.
  - The eleven query names no leaf of plan 1 carries (`is_watertight`, `is_manifold`, `is_orientable`, `is_closed`, `is_connected`, `is_bounded`, `interferes`, `interferes_with`, `min_clearance`, `body_mass_props`, and `feature`) answer "not built yet" naming the bookmark of the old engine's other geometry checks; ζ₁ adds that `Need` row.
- **ζ₂** (#12300):
  - Signal: each query's entry carries the analytic answer `docs/prds/v0_3/kernel-geometry-queries.md` §1 and §8.2 give where they give one; for the rest, an answer the leaf traces on its configuration before writing it. Those sections cover only some of the queries.
  - κ₂ now depends on ζ₂, so ζ₂'s kinds are probed like the others.
- **η** (#12301):
  - K8 adds "three tessellate sections ran (`Counters::sections`)": in one core the third request has the first's key and would be found. Run the three on cores sharing the program and the held shape but not each other's mesh entries, or call the kind's section on the resource directly.
- **θ** (#12302):
  - Leo, 2026-12-17: "Provenance to the bookmark (Recommended)". `created_by_feature` and `split_by_feature` answer "not built yet" naming the bookmark of the old engine's other geometry checks, which owns `feature()`. The signal clause "a provenance selector names the operation by position" is replaced by that refusal, and S2 is restated as "a geometric predicate over a face split by a later cut answers both pieces".
  - `body @ face("top")` is a Frame on main, not a selection: the signal clause becomes "`body @ face("top")` on a cylinder answers the Frame at its top cap (origin at the cap's centroid, +Z along its normal), as main does". Reach it through `topology_attribute_resolver::resolve_unique_by_attribute` (kernel-free) and build the frame in the section, or widen `geometry_ops.rs::construct_frame_from_kernel` to `<K: SectionKernel + ?Sized>` and make `cap_kind_translation` (or its successor, if #4829 moved it) reachable (geometry_ops.rs is kept; it is in this task's files).
  - θ routes `ResolveSelector`, `single(selector)` and the ad-hoc selector through γ's reader request, and lifts the census refusal for them.
  - Every selector name of `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` resolves, except `split` (this leaf's text), `solid_body` (plan 2's ζ resolves a body selector), and: `created_by_feature`/`split_by_feature` (above), `mid_surface` (its records come only from folding shell extraction into the table, which the core does not do) answering "not built yet" naming the bookmark, and the five value queries ζ₁ and ζ₂ carry. One corpus entry per refusal.
  - The select kind's `Out` is a `reify-ir` type (`geometry/ordinal_set.rs`, the set with its `Option<DeclaredTolerance>`), and θ registers the select id in the kernel slot (plan 2 reads both).
  - Depends on #4829, which Leo released whole on 2026-12-17 ("Release it whole; θ waits on it (Recommended)"): θ builds on its result, under which a role keyword on a body resolves by role. #4829 reads role history under a fixed `KernelId::Occt`, so θ's section view records its table under that id (or replaces the constant with a parameter); otherwise `face(b, "top")` selects nothing on the new core.
  - Before #4829 lands, `face(b, "top")` and `face(b, "root")` give the same answer on main (empty plus `TopologyTagStale`); only the ad-hoc form resolves a role keyword.
- **ι** (#12303):
  - The second output has no `aux` mark today (`reify-eval-source/src/member_table.rs::Member`); ι adds it for a `let` and a sub.
  - ι creates the Example 6 entry (display and export-set rows); ζ₁ adds measure rows to it. G7's "`mate` is neither drawn nor exported as `b`'s body" clause is ι's.
  - ι adds two kinds: declare their ids in `kind_ids.rs` and register them in `host/core_calls.rs::this_crates_kinds`.
- **λ** (#12304):
  - Now depends on ζ₁ (S4 compares with `bounding_box`). Carries C2's display-list and `mesh` clauses (from ζ₁).
  - K10's oracle is process-local: the old STEP path writes a hard-coded `/tmp/reify_step_XXXXXX` and other gate tests run at once. Use a counter of temp files created in this process (under `reify-kernel-occt`'s `test-fixtures` feature), or run the export in a child with a private `/tmp`.
  - The export child is a fixed child of each `Output` instance, declared in `instance.rs`; the export kind registers in `member_kinds.rs`.
  - `.3mf` is not a tracked extension: commit no 3MF golden. STL bytes will differ from the old engine's (its `resolution` was informational).
- **κ₁** (#12305):
  - If you edit a file of `crates/reify-eval-core/src/` that a skill's coverage record (`.claude/skills/*/coverage.toml`) lists, re-run that skill's check and set the blob ids in the same change (its "Re-confirming the record"). `tests/infra/test_skill_coverage_records.sh` fails the merge gate otherwise, naming each such skill, even for a comment edit.
  - κ₁ replaces #11889's yes/no judgement with `Kind::compare`, so one method remains: it edits #11889's files (`src/read_answers.rs`, `tests/eval_core/tolerance_check.rs`) and the `.claude/skills/eval-core-*` coverage records #11889's rules name.
- **κ₂** (#12306):
  - Now depends on ζ₂. "The kinds' claims read it" edits each claim site: `realize.rs`, `measure.rs` and its per-query files, `tessellate.rs`, `select.rs`, `export.rs`.
  - Any nextest override (slow timeout) adds `.config/nextest.toml` and pays the full gate.
- **μ** (#12307):
  - C6's after-edit case is μ's: after an edit that leaves no demanded path waiting on a measure, the measure starts no section (counted with `Counters::sections`).
  - If #12119 is already closed when μ lands, append the note to the successor gate its ruling filed, or escalate if there is none.
  - The background section is the deck's sieve `difference` realize (the cancellable boolean), not its export: λ is not upstream. "Urgent" is the harness's own label for the later-asked section.
  - Depends on #11515 (the one-cheap-look rule): the look #12119 asks for ("how many sections the Drop rule starts") needs Drop to exist.
- **ν** (#12308):
  - The test lives at `crates/reify-cli/tests/harness_cli/litter_tray_bottom_deck.rs`, declared by a `mod` line in `crates/reify-cli/tests/harness_cli/main.rs` (reify-cli has `autotests = false`; docs/contributor/harness-layout-contract.md), with dev-dependencies on `reify-eval-instances`, `reify-eval-core` and `reify-eval-geometry`: only `reify-cli`'s targets resolve `CARGO_BIN_EXE_reify`, and reify-cli is already OCCT-touching. The test needs a geometry host outside the corpus runner (whose `geometry_host.rs` is test-only code): give the function that fills the kernel slot and adds OCCT one public home that the runner, ν and μ all call, with no dependency cycle; never copy it.
  - Contract Examples 2 and 6 are entries other leaves create (ζ₁, ι); ν asserts they still pass. The deck's geometry-dependent verdicts come from traits `Rigid` and `Physical`; ζ₁'s `moment_of_inertia` result must be what `eigenvalues` takes.

## 13. Open questions (tactical; decided by the leaf named)

1. **The Rust form of a program, a resource id, `Concurrent` and the fallible make** (α).
2. **The form of the call that reports a broken resource, and of the shareable cancel flag** (α).
3. **Whether realize records its fingerprint always or only when asked** (κ₁).
4. **The size estimate of a realized shape** (ε).
5. **How OCCT's progress reaches `Section::progress`** (ε): through the boolean progress port, on the resource's thread.
6. **The step names** of a call-site child, `brep`, `mesh`, the display list and the export set (γ, ι).
7. **The declared tolerance of each query** (ζ₁, ζ₂), per 5.12.
8. **Which description node forms the probe's families group** (κ₂).
9. **The runner's expectation forms** for a description, a display list, an export set, a mesh and an ordinal set (γ, η, θ, ι).
10. **The exact method list of `SectionKernel`** (ε), and whether θ's widening reaches any helper beyond those 5.7 names.
11. **The name and form of the program's wait for releases, how a core gives its program, and what the wait does when it is called on a thread of one of the program's own resources** (α), per 5.2 rule 7.

## 14. What is not settled, and what would settle it

- **Whether OCCT is repeatable.** Settled by κ₂ per family and version.
- **What a long call costs a slider on a real design, and what a cancel buys.** Settled by μ and the decision task it files.
- **Whether one realize node per operation costs too much.** Settled by μ's counters; D4's alternative is one node per member.
- **Whether the moved drivers and the kept code cover every operation the deck uses through the section view.** Loft, sweep and sewing needed custom mappers on the old engine. Settled by ε and θ; an operation with no record answers "not built yet" for a role or provenance selector over its faces, never a guess.
- **Whether the deck's verdicts on the two engines agree.** Settled by ν; a disagreement is disputed, never edited.
- **Whether the feature-union check accepts the instance crate's dev-dependency.** Settled by δ; if it objects, δ escalates.
- **The order of #12077's and α's contract words.** Settled by Leo's rulings on #12077, then α.

## 15. Design invariants

The project's invariants (`docs/legibility/design-invariants.md`), walked against this sketch.

| Invariant | Where it bears | How it is met |
|---|---|---|
| `nothing-vacuous-and-unowned` | the concurrent resource case; the kernel slot; `SectionKernel` | the concurrent case has K5, Leo's ruling and plan 2's worker pool as owners; the slot is read by the member kind and the adapter; the trait is read by the section view and by every widened kept function |
| `undef-has-provenance` | a geometry call with a missing kind; a selection that finds nothing; a label on a body; a call with an undefined argument | blocked by the member, or `no-kind-supplied` naming the kind; an empty set with its coded warning; the call undefined with its arguments' class |
| `error-severity-exits-nonzero` | no surface yet | every kernel failure is a stored, coded failure the summary counts |
| `declared-intent-consumed-or-diagnosed` | block-level `#precision`; each `Output` parameter; `aux`; a body handed down | the class is read (G4); each parameter honoured or declared ignored with owner (λ, INV-PD-1); `aux` read by both sets; Q22 re-expresses the body |
| `indeterminate-attributable-transient` | a broken resource; a failed make; a cancelled operation | `OutsideFailure::ResourceDead` with its reason; a cancel stores nothing |
| `placeholders-owned-and-loud` | "not built yet" for an operation with no face record and for `split`; the bookmark entries | each names its owning task |
| `diagnostics-carry-codes` | kernel errors, `RepresentationWithin`, a query on the wrong representation, a label on a body, a second OCCT in a process, a wrong resource ask | each has a code |
| `parse-is-value-faithful` | no new grammar | n/a |
| `declared-param-reaches-kernel` | the four `Output` definitions | λ |
| `result-fields-populated-or-owned` | measure results and their tolerance, the mesh, the per-face record | each field is written on the production path; an operation with no record says so |
| `module-sccs-only-shrink` | the new crate; the instance crate's new modules | rule 9 |
| `delegating-kernels-forward-every-capability` | the section view is not a `GeometryKernel` impl; `SectionKernel`'s blanket impl forwards nothing | n/a |
