# Capability manifest: skip unchanged tests, and the builds they need

PRD: `docs/prds/v0_6/skip-unchanged-tests.md`. Machine-readable twin: `docs/prds/v0_6/skip-unchanged-tests.capability-manifest.yaml`. Signal leaf: λ.

Date: 2026-12-25, against reify main `d54b9850179`. Every `grep:` pointer was resolved against that commit as written. A row that says `built here` is checked by its delivered check, which was measured not to hold there, so it gates the leaf that builds it. A `producer:... upstream` row carries no check: the producer's own gates it. No row is FAIL. A producer in dark-factory is an external dependency of the task.

**Gates walked at decompose.** G1: each mechanism's consumer is a later leaf here, or dark-factory's amendment A8. G2: the table of the PRD; the production signals are κ and λ, read from real verify events. G3: nextest's reuse-build flags, the target runner's effect on a report, and how `--workspace` target selection names programs were tried on a small workspace; no `.ri` syntax. G4: the PRD's cross-PRD table; A8 owns the seam. G5: contract in A8.4, boundary rows there and in the PRD; ε is the integration gate. G6: no leaf asserts a saving. α1's comparison is against the spread it measures itself. G7: walked for every leaf against `docs/legibility/design-invariants.md`: `verify-units.toml` is a new place to declare things, so β2 adds its census row and a test; INV-TEST-1 (`check-dep-info`) holds for programs left out because directory names are build inputs. No waiver. New `tests/infra` members register themselves in the change that adds them. No language surface, so no documentation chunk.

## α1. Split build, list and run in every Rust test pass, selecting programs by target (skip-unchanged-tests α1)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| one-command-pass-on-main | `grep:scripts/reify_verify/render.py::_nextest_run` `grep:scripts/reify_verify/render.py::_filter_fragments` `grep:scripts/reify_verify/nextest.py::emit_pass` `grep:scripts/reify_verify/testregion.py::steps` where one command builds, lists and runs | PASS | none (binding only) |
| retry-and-confirm-on-main | `grep:scripts/reify_verify/retry.py::subset` `grep:scripts/reify_verify/confirm.py::_subset_pass` the two paths that start the same steps with bare test names | PASS | none (binding only) |
| partial-build-refusal-on-main | `grep:scripts/reify_verify/policy.py::refuse_partial_dep_info_check` `grep:scripts/harness_layout.py::dep_info_report` the check that expects every harness unit built | PASS | none (binding only) |
| nextest-reuse-flags | built here: runs against binaries already built, with the two metadata flags. Tried with nextest 0.9.136 on a small workspace at decompose | PASS | manual: the flags are nextest's; the leaf's own delivery is the reuse-run check |
| reuse-run | built here: the run step names the binaries metadata | PASS | grep `binaries-metadata` present, `scripts/reify_verify` |
| program-names | built here: one enumeration of a pass's programs | PASS | path present, `scripts/reify_verify/programs.py` |

## α2. Measure, then switch, task verifies to building by target under --workspace (skip-unchanged-tests α2)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| split-upstream | producer:α1 upstream: a build step that takes a list of targets | PASS | none (binding only) |
| narrowing-on-main | `grep:scripts/reify_verify/narrowing.py::narrow` `grep:scripts/reify_verify/testregion.py::resolve` how a task verify narrows today | PASS | none (binding only) |
| selection-report | built here: the report | PASS | path present, `docs/notes/task-verify-target-selection.md` |

## β1. programs.py: selection, facts, launch and build inputs of each test program (skip-unchanged-tests β1)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| split-upstream | producer:α1 upstream: a build and a listing to describe | PASS | none (binding only) |
| dep-info-decoder-on-main | `grep:scripts/cargo_depinfo.py::decode` `grep:scripts/harness_layout.py::locate_dep_info` decoding cargo's record, and finding a unit's newest dep-info | PASS | none (binding only) |
| build-inputs | built here: the document's inputs | PASS | grep `input_dirs` present, `scripts/reify_verify/programs.py` |

## β2. Call dark-factory's test cache around the Rust test passes (skip-unchanged-tests β2)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| calls-upstream | producer:dark-factory A8 C1 and C2 upstream, by an external dependency: `begin`, `open`, `run` and `close` | PASS | none (binding only) |
| documents-upstream | producer:β1 upstream: the documents the calls take | PASS | none (binding only) |
| target-runner-on-main | `grep:.cargo/run-with-occt.sh` `grep:.cargo/config.toml` the runner nextest uses for every test process, and the line that names it | PASS | none (binding only) |
| step-execution-on-main | `grep:scripts/reify_verify/execute.py::_run_plan` `grep:scripts/reify_verify/environment.py::STEP_DROPPED_ENV` where steps run, and where a step's environment is trimmed | PASS | none (binding only) |
| rust-prefix | built here: the prefix | PASS | grep `DF_VERIFY_UNITS` present, `.cargo/run-with-occt.sh` |
| policy-file | built here: the policy file | PASS | path present, `verify-units.toml` |

## β3. Report replayed and left-out tests in the ledger, the attestation and the closing line (skip-unchanged-tests β3)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| calls-upstream | producer:β2 upstream: a session report to read | PASS | none (binding only) |
| ledger-on-main | `grep:scripts/verify-ledger.py::compose_record` `grep:scripts/reify_verify/testcounts.py::nextest_counts` `grep:scripts/reify_verify/attestation.py::write` the ledger record, the test counts and the attestation | PASS | none (binding only) |
| replay-counts | built here: counts from the session report | PASS | grep `would_replay\|replayed` present, `scripts/verify-ledger.py` |

## γ. Call the test cache around infra scripts, and stand the content skip down when it is on (skip-unchanged-tests γ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| counts-upstream | producer:β3 upstream: the closing line | PASS | none (binding only) |
| member-start-on-main | `grep:tests/infra/run_all.sh` `grep:scripts/reify_verify/render.py::_infra_leaf_loop` `grep:scripts/reify_verify/build.py::_infra_checks` the one line that starts a member, and the two other places a script is started | PASS | none (binding only) |
| infra-prefix | built here: the prefix | PASS | grep `DF_VERIFY_UNITS` present, `tests/infra/run_all.sh` |
| content-skip-stands-down | built here: the stand-down | PASS | grep `DF_VERIFY_UNITS_ON` present, `tests/infra/run_all.sh`, `tests/infra/run_all_content_skip_lib.sh` |

## δ. Call the test cache around the GUI tests, and make their run recordable (skip-unchanged-tests δ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| counts-upstream | producer:β3 upstream: the closing line and the attested counts | PASS | none (binding only) |
| gui-run-on-main | `grep:scripts/gui-vitest-run.sh` `grep:gui/package.json` `grep:scripts/reify_verify/testcounts.py::vitest_counts` the command, its `pretest` step, and the reader that withholds an attestation when a count is missing | PASS | none (binding only) |
| outputs-upstream | producer:dark-factory A8 B, through C2 upstream, by an external dependency: an output written again at a replay | PASS | none (binding only) |
| gui-prefix | built here: the prefix | PASS | grep `DF_VERIFY_UNITS` present, `scripts/gui-vitest-run.sh` |

## β4. Run one test class as a merge verify plans it, for recording outside the verify (skip-unchanged-tests β4)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| all-prefixes-upstream | producer:δ upstream: units of all three classes | PASS | none (binding only) |
| role-table-on-main | `grep:scripts/reify_verify/policy.py::ROLE_TABLE` `grep:scripts/reify_verify/cli.py::main` what each role plans, and the command line it joins | PASS | none (binding only) |
| class-command | built here: one class planned as a merge verify plans it | PASS | manual: the command's name is this leaf's to choose; ε compares its units with a merge plan's |

## ε. Integration gate: reify's boundary tests for the test cache (skip-unchanged-tests ε)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| all-calls-upstream | producer:β4 upstream: every place the prefix goes | PASS | none (binding only) |
| member-pattern-on-main | `grep:tests/infra/test_verify_env_ambient_isolation.py` `grep:tests/infra/test_verify_env_ambient_isolation.sh` `grep:tests/infra/run-all-classification.manifest` a Python member, its wrapper, and the manifest that lists members | PASS | none (binding only) |
| boundary-members | built here: the members | PASS | path present, `tests/infra/test_verify_units_boundary.py`, `tests/infra/test_verify_units_boundary.sh` |

## π. Measure tracing on reify's own tests, and whether two builds of one tree are equal (skip-unchanged-tests π)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| harness-upstream | producer:dark-factory A8 P upstream, by an external dependency: the harness | PASS | none (binding only) |
| leave-out-upstream | producer:dark-factory A8 G upstream, by an external dependency: replays and programs left out | PASS | none (binding only) |
| policy-upstream | producer:β2 upstream: the policy file that takes never-trace rows | PASS | none (binding only) |
| trace-cost-report | built here: the report | PASS | path present, `docs/notes/verify-units-trace-cost.md` |

## θ. Allow the test cache in reify's verifies, in log mode (skip-unchanged-tests θ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| gate-upstream | producer:dark-factory A8 I upstream, by an external dependency: every boundary row passes, and the keys exist | PASS | none (binding only) |
| measurement-upstream | producer:π upstream: which classes may be traced in the verify | PASS | none (binding only) |
| cache-block-on-main | `grep:dark-factory-orchestrator.yaml` the `verify_cache` block, today with the four whole-tree modes in log | PASS | none (binding only) |
| classes-allowed | built here: the switch | PASS | grep `^\s+units_rust:\s*auto` present, `dark-factory-orchestrator.yaml` |

## ρ. Reload reify's configuration and confirm the test cache is allowed (skip-unchanged-tests ρ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| switch-upstream | producer:θ upstream: the keys on main | PASS | none (binding only) |
| reload-step | built here: dark-factory's reload step takes the keys; it is on dark-factory's main today (`scripts/reload_orchestrator_config.py`) | PASS | manual: proven by this task's own verdict |

## κ. Check daily: the test cache is live in log mode on every host that verifies (skip-unchanged-tests κ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| reload-upstream | producer:ρ upstream: the running orchestrator took the keys | PASS | none (binding only) |
| live-events | built here: the check's own answer, from real verify events | PASS | manual: proven by this task passing |

## λ. Check daily: Rust tests are being skipped, and programs left unbuilt, in real verifies (skip-unchanged-tests λ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| live-upstream | producer:κ upstream: log mode, whose clean day turns the class on | PASS | none (binding only) |
| rust-on | built here: the check's own answer, from a real verify event | PASS | manual: proven by this task passing |

## μ. Check daily: infra scripts are being skipped by the test cache in real verifies (skip-unchanged-tests μ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| live-upstream | producer:κ upstream: log mode | PASS | none (binding only) |
| infra-on | built here: the check's own answer, from a real verify event | PASS | manual: proven by this task passing |

## ζ. Remove the infra content skip, once the test cache has replaced it for two weeks (skip-unchanged-tests ζ)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| infra-on-upstream | producer:μ upstream: infra scripts replay in real verifies | PASS | none (binding only) |
| content-skip-on-main | `grep:tests/infra/run_all_content_skip_lib.sh` `grep:tests/infra/skip_closures_guard.py` `grep:tests/infra/run-all-skip-closures.manifest` what is removed | PASS | none (binding only) |
| content-skip-removed | built here: the library and its manifests are gone | PASS | path absent, `tests/infra/run_all_content_skip_lib.sh`, `tests/infra/run-all-skip-closures.manifest` |

## ι. Assess whether splitting Rust tests into more, smaller executables would improve throughput, given build cost (skip-unchanged-tests ι)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| live-upstream | producer:κ upstream: recordings of real merges | PASS | none (binding only) |
| layout-rule-on-main | `grep:scripts/harness_layout.py` `grep:docs/prds/merge-gate-compile-cost.md` the layout in force and the decision behind it | PASS | none (binding only) |
| assessment-report | built here: the report | PASS | path present, `docs/notes/test-program-size-assessment.md` |

## η. Close the skip-unchanged-tests PRD: terminal status and what stays live (skip-unchanged-tests η)

| Capability | Evidence | Verdict | Delivered check |
|---|---|---|---|
| live-upstream | producer:κ upstream: the feature is live in log mode | PASS | none (binding only) |
| selection-upstream | producer:α2 upstream: the last code leaf | PASS | none (binding only) |
| terminal-status | built here: the status line | PASS | grep `^\*\*Status:? ?\*?\*? ?\**SHIPPED` present, `docs/prds/v0_6/skip-unchanged-tests.md` |
