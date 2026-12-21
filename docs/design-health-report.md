# Design-health manifest: `reify eval --report json`

*Task 5390. This contract is maintained alongside the tests in the table below.
The producer is `crates/reify-cli/src/design_report.rs`, with
`body_census.rs` and `mesh_properties.rs` beside it, driven from
`crates/reify-cli/src/cmd/eval.rs`.*

`reify eval --report json <file>` prints ONE pretty-printed JSON document on
stdout in place of the `entity.member = value` lines. The document describes
the health of the design: its realized bodies and their census, its undef cells
and why they are undef, its constraint table, each body's world-frame bbox,
volume, centroid and mass, and its diagnostic counts. It is designed for
diffing: the same design always prints byte-identical output, so a regression
between two edits appears as a line diff.

What stays as in plain `reify eval`:

- **Front end.** The evaluation is the same as plain `reify eval`'s: the same
  engine choice, the same realization of a geometry module, the same `--cfg`,
  `--cache-dir` and `--verbose` handling.
- **stderr.** Diagnostics are printed to stderr exactly as plain `reify eval`
  prints them. The `note: <cell> is undef (because: ...)` lines are not
  printed: the report's `undef_cells` carries them.
- **Exit code.** The exit code is the same as plain `reify eval`'s on the same
  file: 1 when any Error-severity diagnostic was reported, else 0.
- **No report.** A compile error, or a constraint re-check that the engine
  refuses (`Error: constraint check failed: ...` on stderr), exits 1 with
  nothing on stdout.
- **`--explain-undef`** widens `undef_cells` exactly as it widens the plain
  notes.

## How this contract is validated

| Section | Guarding test |
|---------|---------------|
| One schema document instead of value lines; `kernel_registered`; exit-code parity; `--report` usage errors | `crates/reify-cli/tests/harness_cli_surface/cli_eval_report_json.rs`: `report_json_prints_one_schema_document_instead_of_value_lines`, `report_json_exit_code_matches_plain_eval`, `report_with_an_unknown_or_missing_format_is_a_usage_error` |
| `diagnostic_counts` | `design_report` unit tests `diagnostic_counts_group_each_severity_by_wire_code_with_uncoded_apart`, `diagnostic_counts_of_no_diagnostics_keep_all_three_severities_at_zero`; e2e `diagnostic_counts_total_the_diagnostic_lines_plain_eval_prints` |
| `undef_cells` | `design_report` unit tests `undef_causes_project_to_kind_cell_and_the_note_text`, `an_op_contract_failure_is_its_own_kind_with_the_note_text`; e2e `undef_cells_name_their_unbound_cause_in_sorted_order`, `explain_undef_widens_the_undef_cells_to_the_unbound_inputs` |
| `constraints` | `design_report` unit tests `constraint_entries_project_id_label_status_and_reason`, `constraints_sort_by_entity_then_numeric_index`; e2e `constraint_table_carries_realized_verdicts` |
| `bodies`: bbox, volume, centroid | `mesh_properties` unit tests (`a_cube_has_its_bbox_volume_and_centre`, `translating_a_cube_shifts_its_centroid_and_keeps_its_volume`, `an_unwelded_triangle_soup_measures_as_its_welded_cube`, `an_empty_mesh_has_no_bbox_volume_or_centroid`, `a_flat_quad_has_a_bbox_but_no_volume_or_centroid`, `a_tilted_flat_quad_has_no_volume_or_centroid`, `a_cube_missing_any_one_face_has_no_volume_or_centroid`, `an_open_ended_square_tube_has_no_volume_or_centroid`, `a_cube_with_one_face_wound_inward_has_no_volume_or_centroid`); e2e `bodies_carry_world_frame_bboxes_and_a_density_derived_mass` |
| `bodies`: identity, module, mass | `body_census` unit tests `bodies_are_sorted_by_path_and_carry_their_identity_and_measures`, `mass_is_volume_times_the_instances_own_material_density_else_null`, `an_unparsable_entity_path_keeps_the_body_with_a_null_instance`; e2e `bodies_carry_world_frame_bboxes_and_a_density_derived_mass` |
| `census` | `body_census` unit tests `census_counts_instances_and_bodies_per_module_and_template`, `a_template_with_no_module_binding_renders_module_null`, `a_null_module_row_sorts_before_every_named_module`; e2e `census_attributes_imported_templates_to_their_module` |
| `surfacing_errors` | `design_report` unit test `surfacing_errors_keep_only_the_errors_the_tessellating_pass_adds`; the constraint-verdict test it applies, `check_verdict::is_constraint_verdict_tests`; e2e `surfacing_errors_are_empty_when_every_body_surfaces` |
| A body's `template` is its declaring template | `crates/reify-eval/tests/sub_placement_surfacing.rs::every_surface_names_the_template_of_its_realization` |
| Determinism and ordering | `design_report` unit test `to_json_renders_every_section_sorted_whatever_order_the_fields_hold`; e2e `the_report_is_deterministic_and_every_section_is_sorted` |

The e2e fixture is `crates/reify-cli/tests/fixtures/design_health/` (`main.ri`
imports `frames.ri`). The unit tests live in each module's `#[cfg(test)] mod
tests`. Run them with `cargo test -p reify-cli --bin reify -- design_report
body_census mesh_properties check_verdict::is_constraint_verdict_tests` and
`cargo test -p reify-cli --test harness_cli_surface cli_eval_report_json`.

---

## Schema `reify-design-health/v1`

All lengths are SI metres, volumes m^3, masses kg. "Sorted" means sorted by
Rust's `Ord` on the string or tuple, i.e. byte order for strings. A JSON
object's key order is deterministic (alphabetical today) but carries no
meaning: read keys by name.

### Top level

| Key | Type | Meaning |
|-----|------|---------|
| `schema` | string | Always `"reify-design-health/v1"`. A change that breaks this contract bumps the version. |
| `entry_module` | string | The entry file's declared module path, dotted (`main`, `a.b`). |
| `realized` | bool | `true` when the design was realized on a kernel-backed engine (a module with geometry). `false` means a pure evaluation, so `bodies`, `census` and `surfacing_errors` are empty. |
| `kernel_registered` | bool | `true` when the engine that evaluated the design has a default geometry kernel registered, the kernel the tessellating pass uses. It says only that a kernel is present, not which one: the engine files its kernel under a synthetic registration name, so the kernel's identity is not readable from it. |
| `bodies` | array of [body](#bodies) | Every surfaced realization, sorted by `path`. |
| `census` | array of [census row](#census) | One row per `(module, template)`. |
| `surfacing_errors` | array of string | See [`surfacing_errors`](#surfacing_errors). Sorted. |
| `undef_cells` | array of [undef cell](#undef_cells) | Sorted by `cell`. |
| `constraints` | array of [constraint](#constraints) | Sorted by `(entity, index)`. |
| `diagnostic_counts` | [object](#diagnostic_counts) | The diagnostics printed to stderr, counted. |

### `bodies`

One entry per realization surfaced by the tessellating pass (see
[Limits](#documented-limits)). Aux bodies are included, with
`default_visible: false`.

| Key | Type | Meaning |
|-----|------|---------|
| `path` | string | The realization node id as the engine renders it: `Root#realization[i]`, or `Root.sub.sub#realization[i]` for a body of a composed sub-instance. The sort key. |
| `instance` | string or null | The instance part of `path` (`Root.sub.sub`), parsed by `RealizationNodeId`'s `FromStr`. `null` when `path` does not parse; it is never guessed. |
| `realization` | integer or null | The realization index `i`; `null` exactly when `instance` is. |
| `template` | string | The name of the template that declares this realization (`MeshSurface.template`). |
| `module` | string or null | The dotted path of the module declaring `template`: the entry module for the entry's own templates, the import's module for an imported one. `null` only for a template absent from the program's bindings. |
| `default_visible` | bool | `false` for aux bodies and any descendant of an aux sub. |
| `bbox` | `{"min": [x,y,z], "max": [x,y,z]}` or null | The world-frame axis-aligned box around the tessellated mesh's vertices, in m. `null` for a mesh with no vertex. |
| `volume` | number or null | The enclosed volume of the tessellated mesh in m^3, by the divergence theorem in f64. `null` unless the mesh satisfies the mesh contract (`Mesh::check_mesh_contract`: closed and consistently wound on its bit-exact position weld), because only then is the sum a volume. So an empty, flat or open mesh (a sheet or face body, an open shell), an inconsistently wound one, or one breaking another contract obligation such as a zero-area triangle, gets `null`. `centroid` and `mass` follow it. |
| `centroid` | `[x,y,z]` or null | The world-frame centre of that volume, in m. `null` exactly when `volume` is. |
| `mass` | number or null | `volume` × the owning instance's material density, in kg. See the mass limit below. |

### `census`

One row per `(module, template)` among the bodies, sorted by
`(module, template)`. A `null` module sorts first.

| Key | Type | Meaning |
|-----|------|---------|
| `module` | string or null | As on the body. |
| `template` | string | As on the body. |
| `instances` | integer | The number of distinct `instance` values among the row's bodies. A body with a `null` instance counts toward `bodies` but not here. |
| `bodies` | integer | The number of bodies. |
| `instance_paths` | array of string | The distinct instances, sorted. |

### `surfacing_errors`

The Error messages of the tessellating pass that produces `bodies`, sorted,
keeping only those that:

- the front end did not already report (matched on severity, code and
  message), and
- are not constraint verdicts (`ConstraintViolated`, `ConstraintIndeterminate`),
  which the `constraints` table carries.

An error the front end printed is counted in `diagnostic_counts` and not
repeated here, so an empty list means the second pass found no failure beyond
the evaluation's. That pass's values and other diagnostics are dropped, so
`diagnostic_counts` and the exit code are unaffected. Empty when `realized` is
`false`.

### `undef_cells`

The undef cells plain `reify eval` explains. By default these are the undef
cells among the printed values. Under `--explain-undef` they are every undef
cell of the engine's snapshot, including unbound input params and internal
cells. A cell is listed even when the tracer recorded no cause for it, with
`"causes": []`.

| Key | Type | Meaning |
|-----|------|---------|
| `cell` | string | The cell id, `Entity.member`. The sort key. |
| `causes` | array of cause | Sorted by `(kind, text)`. |

A cause is `{"kind": string, "cell": string or null, "text": string}`. `text`
is the wording of the stderr note (`format_undef_cause`), so the two outputs
cannot drift. The `kind` vocabulary:

| `kind` | `cell` | Meaning |
|--------|--------|---------|
| `unbound` | the unbound param | A required param with no default and no caller-supplied value. |
| `awaiting_solve` | the unsolved param | An `auto` param the solver left unresolved: no solver was attached, or the solve did not set this cell. |
| `solve_failed` | null | The template's constraint solve failed (infeasible or no progress); `text` carries the detail. |
| `op_contract_failed` | null | An operation returned undef on determined inputs (a contract violation); `text` names the diagnostic code. |
| `user_undef` | null | The param's default is an explicit `undef`. |
| `awaiting_realization` | null | A realization-dependent member (a feature's datum, a selector's geometry) was evaluated with no realized world attached. |

The causes start from today's `UndefCause` strings. They are to be upgraded to
the eradicate-silent-undef provenance chains under the same `kind` field:
#5399 (the unexplained-undef backstop), #5400 (`reify check` reports undef
causes), #5401 (`MemberResolutionFailed`) and #5402 (`CollectionEvalFailed`).
A new cause variant adds a `kind` value. An existing `kind` keeps its meaning.

### `constraints`

The snapshot's constraint graph re-checked against the front end's values,
which for a geometry module are the realized ones. Sorted by `(entity, index)`,
with the index compared as a number, so `P#constraint[2]` precedes
`P#constraint[10]`.

| Key | Type | Meaning |
|-----|------|---------|
| `id` | string | The constraint node id, `Entity#constraint[i]`. |
| `label` | string or null | The constraint's label, when it has one. |
| `status` | string | `satisfied`, `violated` or `indeterminate`. |
| `reason` | string or null | Why an `indeterminate` verdict could not be decided (the `IndeterminateReason`'s Display, e.g. `undefined inputs: Printer.gap`). `null` on a definite verdict. |
| `reason_class` | string or null | `transient`: the verdict may resolve on another run or evaluation surface, or once the inputs change. `structural`: the verdict is provably the same on every run. `null` on a definite verdict. |

Operand values are not emitted: no public result type carries them.

### `diagnostic_counts`

`{"Error": counts, "Warning": counts, "Info": counts}`. All three severity keys
are always present, named by `Severity::as_wire_str`, so a count moving off zero
is a value change rather than a new key. `counts` is
`{"by_code": {<code>: n, ...}, "uncoded": n}`. A code is named by its serde wire
name (PascalCase, e.g. `ConstraintViolated`), and `by_code` holds only codes
that occurred. The counted diagnostics are exactly the `severity: message`
lines printed to stderr. The verdict diagnostics of the constraint re-check and
the tessellating pass's diagnostics are not counted.

## Documented limits

- **Mass.** reify has no engine-level body-to-material association: mass is a
  user-written expression. So `mass` is given only where the stdlib `Material`
  convention supplies a density: the owning instance's own `material` cell,
  among the values plain `reify eval` prints, must be a structure instance whose
  `density` field is a mass-density scalar. Otherwise `mass` is `null`. A
  material on a parent instance is not inherited by its subs' bodies.
- **Masses are per body and not additive.** Every surfaced realization of an
  instance gets `volume` × that instance's density, and the surfaced
  realizations include the intermediate operands of a boolean and its tool
  bodies, not only the final part. For `let blank = box(...)`,
  `let hole = box(...)`, `let part = difference(blank, hole)` under a steel
  `material`, the instance has three bodies, and the `hole` tool gets a steel
  mass too. So the sum of `mass` over an instance's bodies is not the
  instance's mass, and the report does not yet mark which body is the final
  part.
- **Tessellation accuracy.** `bbox`, `volume`, `centroid` and `mass` are
  measured on the world-placed tessellated mesh (f32 vertices), not on the
  exact solid. Curved faces carry the tessellation tolerance, and flat-faced
  solids carry about 1e-7 relative f32 rounding.
- **Constraint verdicts are not `reify check`'s.** The table is the constraint
  graph re-checked against the evaluated (and, for a geometry module, realized)
  values. `reify check` also measures some verdicts through extra kernel
  passes: geometric GD&T conformance, DFM rules and representation-tolerance
  (`RepresentationWithin`) checks. Those verdicts may show `indeterminate`
  here where `reify check` decides them.
- **Bodies come from a second pass.** Only in report mode, a realized design is
  surfaced by a second, tessellating realization pass on the same engine. The
  pass goes through the engine's realization cache, but it still costs time,
  and under `--verbose` the persistent-cache counters include its lookups.
  `realized: false` designs run no second pass.
