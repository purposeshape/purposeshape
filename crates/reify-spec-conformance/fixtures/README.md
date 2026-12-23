# `crates/reify-spec-conformance/fixtures/` — Ring-1 language-spec conformance corpus

The fixture corpus for the language-spec conformance suite
(PRD `docs/prds/v0_6/spec-conformance-suite.md`, D2). Seeded by leaf β (#6759);
the corpus itself belongs to leaf η (#6765) and the Phase-3 waves.

## Layout

    crates/reify-spec-conformance/fixtures/<section>/<name>.ri

One directory per spec section — **never a flat pile at the tree root**.
`../tests/fixture_tree.rs` pins that structurally: no loose `*.ri` at the root,
at least one `*.ri` somewhere beneath. Non-`.ri` files at the root (this README)
are fine.

A section directory is named by its **spec section number**, exactly as the
spec numbers it (`^[0-9]+(\.[0-9]+)*$`, e.g. `9.2` for §9.2), and the corpus is
exactly one level deep: `fixtures/9.2/comparison_with_undef_is_bool.ri`. The
harness reports any other directory name, a nested `.ri`, or a loose root `.ri`
as a layout error. The rule's one home is `../src/layout.rs`.

Cite a fixture by **full repo-relative path** everywhere — probe sets,
capability manifests, PRD prose, task `metadata.files`. Bare `fixtures/<name>.ri`
and bare stems are unresolvable by machine; this is the same rule the placement
standard in `tests/prd-gate/README.md` imposes on every other fixture tier.

## Must-reject fixtures are chartered residents

Deliberately unparseable, deliberately-diagnostic-emitting and deliberately
spec-violating `.ri` files belong here **by design**. A conformance corpus that
could only hold well-formed programs would test half the spec: every "the
compiler must reject X" clause needs a committed X. So nothing in this tree is
required to parse, to type-check, or to pass `reify check`.

## Repo-wide walkers, and their exclusion arms

Most zero-Error / corpus walkers in the repo are *explicit-inclusion* (the Lezer
grammar ledger's `CORPUS_ROOTS`, `examples_smoke`, the eval-side corpus gates),
so each is blind to this tree by construction. A walker that does reach this
tree carries a **registered exclusion arm** for this directory, stating its
reason. Among them:

- `crates/reify-cli/tests/harness_cli/corpus_no_bare_scalar.rs` walks
  `crates/**/*.ri`: bare-`Scalar` rejection is itself a spec clause this suite
  must be free to test with a violating fixture.
- `crates/reify-syntax/tests/harness_syntax_grammar/tracked_ri_parse_guard.rs` sweeps
  every tracked `.ri`. Its `UNSWEPT_RI_TREES` row for this tree skips the
  tree's UNDECLARED members unread, because nothing here is required to parse.
  A member declared in its `MUST_ERROR_RI_FIXTURES` is still read and checked.

## `_placement-probe/` — the one non-section resident

A leading `_` on a directory directly under `fixtures/` marks it as **not a spec
section**. Leaf γ's manifest generator and directive harness walk
`fixtures/**/*.ri` and **must skip `fixtures/_*/`** — that obligation travels
with the code in `../src/lib.rs`, Obligation 2.

`_placement-probe/placement_probe.ri` is the only such resident today. It is a
**sentinel**: unparseable, and carrying a real bare `Scalar` annotation, so it
is a live violator sitting under `corpus_no_bare_scalar.rs`'s exclusion arm
above. The guard's own
`spec_conformance_placement_probe_is_a_live_violator` test, beside the arm, reds
if it stops violating, which is what keeps the arm from going vacuous. Delete
the arm, narrow its path, or move this tree, and `corpus_has_zero_bare_scalar`
reds naming the probe. If that guard is ever retired (it becomes
compiler-redundant once γ adds `E_BARE_SCALAR`), retire the probe with it.
The walker survey and seeded-mutation evidence behind this arrangement are in
the #6759 commit history.
`placement_probe.ri` is also a declared `CstFault` entry of the tracked-`.ri`
parse guard's `MUST_ERROR_RI_FIXTURES`, so a change that makes it parse cleanly
reds `cargo test -p reify-syntax` until the entry is removed.

## Fixture format

The vocabulary's one home is `../src/fixture.rs` (`KEYS`); the line grammar is
`../src/syntax.rs`. In short:

- **Directive block.** The leading run of blank and `//` comment lines is the
  header. Each `//@ key: value` line in it is a directive. `anchors`, `tier`,
  `driver` and `mode` are required. An unknown key, a repeated non-repeatable
  key, an unknown or tombstoned anchor, or an unknown mnemonic is a hard error.
  A `//@` line after the first source line is misplaced. Directive
  combinations that could never pass, or that nothing judges, are shape
  violations (`shape_violations` in `../src/fixture.rs`): `phase`, `code` and
  `//~ ERROR` annotations belong to `mode: reject` only.
- **Value mode.** A `mode: value` fixture declares `regime: closed-form` and
  one `query: <cell> == undef|true|false`. The expected side is that closed
  set, so a value that is not a Bool or undef is asserted by reducing it to a
  Bool in the fixture's own source (`let r : Bool = (if c then 5mm else w) ==
  5mm`): a wrong undef keeps the comparison undef, and a wrong number makes it
  true or false, so every wrong answer FAILs. A Bool/undef expectation is
  exact, so `regime: iterative` is a shape violation on a value fixture. A
  value FAIL's fingerprint is `<fixture>@wrong-value`, with neither value in
  it.
- **Annotations**, in two placements. A trailing `<code> //~ ERROR E_X` binds
  to its own line. A standalone `//~ WARN W_X` line binds to the nearest
  preceding source line. `ERROR` takes an `E_` mnemonic and `WARN` a `W_` one.
  Mnemonics resolve through `DiagnosticCode::from_mnemonic`, so fixtures match
  typed codes, never message text.
- **Verdicts.** Each (fixture, anchor) pair gets one of PASS, FAIL, UNPROVABLE
  (no runner for the fixture's tier and driver, or a runner that could not
  observe it, with the reason), BASELINED (a
  FAIL whose fingerprint is a row of `../divergence-baseline.txt`) or WAIVED
  (`deferred: #NNNN <reason>`).

## Runners and the parity gate

- **The fast tier runs on the check-faithful rung.** A `tier: fast` fixture is
  compiled by `reify_test_support::check_faithful::check_file` at its own path:
  the same front end `reify check` runs, with the real constraint checker, the
  strict program compile and the file stem as module identity. That rung is in
  a dev-only crate, so only this crate's test targets register the runner
  (`../tests/support/mod.rs`); the bins report the fast tier UNPROVABLE, and
  #12143 brings it to them. The rung stops after compiling, so a `phase: eval`
  fixture is UNPROVABLE until the shared engine constructor, #6773, exists.
- **The fast `eval` runner observes `mode: value` only.** After the same
  front end it evaluates the compiled cells with reify-expr's `eval_expr`
  (`reify_test_support::expr_value`): operator semantics, not `reify eval`'s
  engine. There is no solve, no determinacy snapshot and no realization, so
  any other `driver: eval` mode, and a module reading a determinacy
  predicate, is UNPROVABLE naming #6773. Its reader is the old engine's, so
  a user function is not entered with an undefined argument.
- **The parity gate** (`../src/parity.rs`, gated by `../tests/parity_gate.rs`)
  compares what the library rung reports for a fixture with what a trusted
  `reify` binary reports for it, as multisets of (severity, code, phase, span)
  keys. Message text is not compared. A disagreement is a FAIL whose
  fingerprint kind is `parity-divergence`, and it is baselined in
  `../divergence-baseline.txt` like any other row. The binary is trusted only
  through `scripts/reify-bin-freshness.sh resolve`: a missing or stale binary
  makes the fixture UNPROVABLE with that script's reason. Today a trusted
  binary is UNPROVABLE too, because `reify check` prints no structured
  diagnostics until `--json` lands (#6800).

`../manifest.json` is **generated, never hand-written**:
`cargo run -p reify-spec-conformance --bin spec-conformance-manifest-gen -- --write`.
`../tests/real_corpus.rs` reds when it drifts from this tree.

The `9.2/gen_*.ri` fixtures are **generated, never hand-edited**. They are
the finite §9.2 tables (Kleene logic, strict comparison and arithmetic, the
conditional), one case per file, with each expected value derived from the
operator's definition in `../src/generated.rs`. Regenerate them with
`cargo run -p reify-spec-conformance --bin spec-conformance-fixture-gen -- --write`,
then regenerate `../manifest.json`. `../tests/section_9_2.rs` reds on a
missing, hand-edited or stale `gen_` file. A hand-written fixture never takes
the `gen_` prefix.
