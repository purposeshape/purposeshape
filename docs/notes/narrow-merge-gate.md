# Narrow merge gate: reify's adoption record

Reify adopts dark-factory's narrow merge gate (task 11729, on dark-factory
task 11763). The mechanism is dark-factory's and is not restated here: the
two classes, the global form reify uses, where the decision sits in the merge
lane, the docs merge lane, the kill switch and dark-factory's own residual
risks are in dark-factory `docs/narrow-merge-gate.md`. This note records what
reify chose and why: the allowlist, the forcing list and the census behind it,
the two command sets, and the risks reify accepts.

The configuration is the `narrow_merge_gate` block and
`git.merge_config_only_full_gate_globs` in `dark-factory-orchestrator.yaml`.
`tests/infra/test_narrow_merge_gate_policy.py` holds the policy to its census;
`tests/infra/test_verify_narrow_merge_gate.py` pins the plan the docs command
builds.

## The allowlist

`docs_paths: ["*.md", "docs/**/*.md"]`, read with dark-factory's matcher
(`narrow_gate_class.py::matches_path_glob`), where `*` stays within one path
segment. So `*.md` admits only the root's `README.md`, `CLAUDE.md` and
`AGENTS.md`, and `docs/**/*.md` admits markdown at any depth under `docs/`.

- `AGENTS.md` is a tracked symlink to `CLAUDE.md`. Both are admitted, so a
  change to either is a docs change; the policy test checks that an admitted
  symlink points at another admitted path.
- `.claude/**` is out. Rust tests read it as data
  (`crates/reify-audit/tests/skill_registration_parity.rs` and others), and
  no narrow set runs those cargo suites.
- `docs/**/*.yaml` is out. The capability-manifest sidecars and the
  legibility configuration are machine-read.
- Markdown under `crates/` is out, since `*.md` does not cross `/`. The doc
  chunks under `crates/reify-mcp/src/tools/chunks/` are `include_str!`'d and
  read by reify-compiler's `harness_doc_chunks` suite.

## The forcing list and its census

A merge touching a forced path takes the full gate. A path is forced when
`scripts/verify-pipeline-guard.sh requires-full-gate` claims it, or when it
matches a `git.merge_config_only_full_gate_globs` entry. Those globs use
fnmatchcase, so `*` crosses `/`.

The census has two halves.

**The mechanical floor** is `test_narrow_merge_gate_policy.py`. It fails when
one of these is neither forced nor otherwise covered:

- **B. Docs readers.** A non-comment line in `tests/`, `scripts/`, `hooks/`,
  `crates/`, `gui/` or `tree-sitter-reify/` that names an admitted path, whole
  or as split segments (`'docs', 'x.md'`). An infra-test reader may instead be
  covered by a `scripts/verify-pipeline-infra-tests.txt` row, which the narrow
  docs command runs. Any other site may instead be listed in `NOT_A_LIVE_READ`,
  each entry with its reason: a pointer in a message, a citation carried as
  data, a fixture path, a path handed over as a name. The matcher and that
  table live in `tests/infra/docs_reader_census.py`.
- **C. Rust self-readers.** The `.rs` targets of `include_str!` and
  `include_bytes!`, every trybuild input, and every `.rs` path a trybuild
  `.stderr` quotes.
- **D. Comment-gated Rust files.** Cargo tests the comments set never runs
  whose verdict turns on comment text in named files:
  - every file a reify-audit G-allow pin test names, which must keep its
    `// G-allow:` marker;
  - `crates/reify-audit/src/*`, whose orphan audit `tests/g_allow.rs` holds at
    zero. The gate sets `REIFY_REQUIRE_ORPHAN_AUDIT=1`, so these never skip;
  - each file carrying a `// version-id-gate: allow` or `// ds-sentinel:allow`
    escape that a cargo gate honours.

**The manual census** covers readers a literal match cannot see.

(i) Whole-subtree docs readers:

| Reader | Disposition |
|---|---|
| reify-audit PCITE (`MANIFEST_ROOT` `docs/prds/`) | `docs/prds/*.capability-manifest.md` forced: its floor guard reads them. Its oracle excludes `PROSE_ROOT` `docs/`. |
| reify-audit PPRDSTATUS (`PRDS_PREFIX` `docs/prds/`) | A report-only lane; its tests are hermetic. `docs/prds/kernel-seam-contracts.md` is forced. |
| reify-audit POLDCORE | Reads `docs/notes/old-evaluation-core-hold.toml`, which is not admitted. |
| reify-audit PDIAG, PDSSENTINEL | Read `.rs` only. They name docs in messages. |
| `scripts/docs-truth-sweep.py` | An offline timer, not a gate. Its test is hermetic. |
| `scripts/delivered_check_drift.py` | Reads the `.yaml` sidecars under `docs/prds/`, which are not admitted. |
| `scripts/prd-gate-fixture-census.py` | A report, not a gate. Its test builds scratch repos. |
| `scripts/check-manifest-fixture-citations.py` | Reads every capability manifest. Every narrow run selects its gate through `STAGED_WHOLE_TREE_LEAVES`. |
| `tests/infra/test_affected_crates_lib.sh` | Hands `docs/*.md` paths to `affected_crates` as names. |
| `tests/infra/test_e3_*.py` | Read `.py` and `.json` under `docs/prds/v0_6/e3-granularity/analysis/`. |

Content readers no narrow set runs are forced: `docs/reify-language-spec.md`,
`docs/prds/v0_6/units-length-gate-completion.md`,
`docs/architecture-audit/g-tool-baseline-report.md`,
`docs/prds/kernel-seam-contracts.md`,
`docs/prds/struct-ctor-field-type-conformance.survey.md` and the capability
manifests. Docs read only by an infra test take a map row instead.

(ii) Whole-tree `.rs` readers, in `tests/infra`, `scripts` and cargo tests:

| Reader | Disposition |
|---|---|
| `tests/infra/source_count_ratchet.py` members (analysis stratum, compiler namespace, debug-server gating boundary, type-walker adoption) | Joined the reader tuple: the engine removes only `//` comments, so a `/* */` body reads as code. |
| `test_infra_adoption_ratchet` (`adoption-ratchet.manifest`) | Joined the tuple: rows count `//` hits in build scripts and `G-allow` lines. |
| `test_no_new_wallclock_rust_deadlines`, `test_no_prebuilt_reify_bin_spawn` | Joined the tuple: each honours an escape comment. |
| `test_heavy_filter_atoms` | Joined the tuple: a `//` line inside a `#[test]` attribute run resets its scan. |
| `scripts/check_event_inventory.sh` | Joined the tuple: it greps `.emit("…")` over raw `gui/src-tauri` text. |
| `test_kinematics_typed_dispatch_ratchet`, `rust_construct_ratchet` | Ignore comment-only changes (comment-dropping views). |
| `scripts/assert-module-scc.py` | Ignores them (lexed view). |
| `scripts/test_pm_standardization.sh` | Reads `package.json` and `.gitignore` only. |
| reify-constraints `adoption_ratchets.rs` | Ignores them (`View::Code`). |
| reify-solver-elastic `adoption_ratchets.rs` | Reads doc comments (`View::CodeAndDocs`), so `crates/reify-solver-elastic/src/*` and `tests/*` are forced. |
| PDSSENTINEL's live-tree test | Scans raw lines, so its whole scope is forced: reify-compiler `src/{entity,functions,traits,expr,poison,member_access}.rs` and `src/conformance/*`. |
| reify-test-support tracing hygiene | Skips `//` lines. |
| reify-test-support temp-dir hygiene | Accepted residual, below. |
| reify-cli `corpus_has_zero_bare_scalar` (`harness_cli/corpus_no_bare_scalar.rs`) | Accepted residual, below: its predicate skips only lines that start with `//` and strips a trailing `//` comment, so a `/* */` body line in any `.rs` under `crates/` or `gui/src-tauri/` reads as code. |
| reify-geometry INV-GEO-5 wrapper lint (`kernel_wrappers_forward_every_capability.rs`) | Accepted residual, below: it counts `/// INV-GEO-5 masked:` doc lines across `crates/` and holds the count equal to `MASKED_ACCESSOR_CEILING` (0). No file carries the marker today, so section D has no carrier to force; the marker joins section D's `ESCAPE_MARKER_GATES` once one does. |

## The command sets

**Docs set.** `global_commands.docs.test_command` is
`./scripts/verify.sh all --scope branch --include-infra --narrow-merge-gate`.
It is a `verify.sh` entry point rather than a list of raw scripts, because
`scripts/reify_verify/selection.py` is the one place infra selection lives.
The switch plans the selective infra tier over the branch delta and nothing
else: no nextest, clippy, GUI, static-gate, compile-gate, freshness or
dep-info step, and no cargo step but the reify-audit pre-build below. It runs:

- the mapped rows of `scripts/verify-pipeline-infra-tests.txt`;
- `STAGED_WHOLE_TREE_LEAVES`;
- the PTODO leaf with `REIFY_PTODO_RATCHET_REQUIRED=1`;
- the pdiag, pdoccover, pdrop and manifest-fixture-citation branch ratchets,
  the harness-layout trigger and the lock-charter selector.

For a delta holding a `.rs` path it also runs every Rust-comment reader in
`scripts/reify_verify/selection.py`: the `RUST_COMMENT_LEAVES` (PTODO,
PLINECITE and the census (ii) ratchet members above) and the
`RUST_COMMENT_STATIC_CHECKS` (`check-nan-safe-ordering.sh`,
`check-compute-trampoline-registration.sh`, `check_event_inventory.sh` and
`tests/sync_comments_test.sh`). Those two tuples are the one place a further
Rust-comment reader is added. PTODO and PLINECITE drive the reify-audit
binary, so the plan first runs `cargo build --release -p reify-audit` under
the prebuild wall (`REIFY_VERIFY_PREBUILD_TIMEOUT`, 45m by default) and
asserts the binary exists, as the full gate's infra pool does. Without it, a
verify lane whose binary is absent or stale would build it inside a leaf's
10m wall, and a cold build can take longer than that: a false red.

**Comments set.** `lint_command` is
`cargo clippy --workspace --all-targets -- -D warnings`, and `test_command` is
`cargo test --doc --workspace`. dark-factory rewrites `--workspace` to `-p`
for the crates owning the changed `.rs` files, and chains the docs command
ahead of each slot, so the comment readers above run on every comments merge.
Clippy compiles the touched crates, which catches a doc comment that breaks
the build: a `///` that documents nothing, an inner doc comment out of place,
`unused_doc_comments` under `-D warnings`, and a `#[doc = include_str!]`
whose target is gone.
dark-factory's global form vouches for `.rs` only, so a `.py` comment change
takes the full gate.

## How the narrow delta is derived

The delta is `merge-base(main, HEAD)..HEAD`. In a dark-factory merge worktree
that is base..merge commit. In a speculative chain whose base has not landed
yet, it over-approximates (it includes the earlier stacked items), which only
selects more. With no merge base, or with `MERGE_HEAD` present, the run fails
wide to `--scope all` (contract C5), which is the full gate. Contract C2's one
sanctioned exception is this switch: `docs/prds/verify-scope-contract.md` §C2.

## Accepted residual risk

- `pg-drift:allow` is selection input to the planner, not a check, so nothing
  in a narrow set verifies it.
- Derive-macro doc text (clap `--help`, schemars descriptions) is visible at
  runtime, and the comments set runs no test that renders it.
- PLINECITE's ratchet half skips when its binary is stale and cannot be
  refreshed, because it has no REQUIRED knob of its own. PTODO has one and
  sets it.
- reify-test-support's temp-dir hygiene sweep reads regular `//` comments by
  design, so commented-out temp-dir code in any `.rs` can red it. It can be
  neither forced nor run by a narrow set.
- Two cargo tests read comment text in any `.rs`, and neither can be forced
  file by file or run by a narrow set. reify-cli's
  `corpus_has_zero_bare_scalar` reads `/* */` comment bodies under `crates/`
  and `gui/src-tauri/`, so a block-comment line such as
  ` * returns -> Scalar` can red it. reify-geometry's INV-GEO-5 wrapper lint
  counts `/// INV-GEO-5 masked:` doc lines across `crates/` against a
  ceiling of 0, so adding one to a delegating kernel wrapper reds it.
- A whole-tree reader outside both censuses.

## Backstops

dark-factory's doc names the main-tip sweep as this class's backstop. Reify
retired that sweep (`main_tip_sweep_enabled: false`, 6e662035a9, gate
esc-10458-1 ruling 4), and dark-factory task 12492 has since removed the sweep
and that key. Leo's ruling of 2026-12-13 (esc-11729-3) enables the
gate without it and accepts these in its place:

- (a) every later code merge's full gate over the new main;
- (b) dark-factory's reactive main-health probe;
- (c) the weekly warm-verify shadow cold leg;
- (d) the task-role verify the branch already passed.

## Kill switch

Set `narrow_merge_gate.enabled: false` in `dark-factory-orchestrator.yaml` and
run `mcp__escalation__reload_config`. The block is green tier, so no restart
is needed.
