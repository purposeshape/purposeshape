# PRD: reify-audit PLINECITE — stale hard line-cite detector (scope decision record)

**Status:** active — scope decided and built by #6935, which coalesced #5872 and #5874; spelled lead-ins added by #9188; the merge-time gate, the D16 scope, the nine cite targets and `--rename` built by #8822 (S24 ο), which promoted INV-DOC-1.

Measurements and code anchors taken at main 12d47d8429 (2026-10-11); counts are
dated, not live. The `<file>:<line>` examples quoted below are part of that dated
record.

## 1. Problem

Comments that cite source by `<file>:<line>` rot silently. Any edit above the
target moves it, nothing validates the number, and the comment then points a
reader at unrelated code. The repo has rediscovered this repeatedly: #3656,
#5837, #5854, #5856, #5861, #6064, #6990, #7056, #7403, #7786, #8073, #8305,
#8316. Each rediscovery ended in a manual sweep and a restated convention:
cite the enclosing symbol, never the line (canonical memory topic
`cite-code-by-symbol-not-file-line`).

A convention alone has measurably not held:

- **stdlib regressed.** #5856 swept `crates/reify-compiler/stdlib/*.ri` to
  about zero comment cites. At 12d47d8429 there are 7, in 3 files
  (`materials_fea.ri` 5, `materials_mechanical.ri` 1, `trajectory.ri` 1).
- **crates/*/src grew.** Using #5874's exact command, comment-leading lines
  carrying a `.rs:`/`.ri:` cite under `crates/*/src` went from 716 lines in 163
  files at 587109618a (2026-07-30) to 918 lines in 190 files at 12d47d8429:
  +202 in about ten weeks, with no detector.

## 2. Decisions

| Question | Decision | Section |
|---|---|---|
| Build a detector? | Yes. The convention has not held (§1). | — |
| Design | Syntactic: report every hard cite, resolve none. | §3 |
| Grammar | Whole comment lines only, read in each file's own comment syntax (`//` or `#` leaders, block-comment lines included); targets `.rs .ri .sh .py .ts .tsx .toml .yaml .yml`; colon and measured spelled lead-ins; decline-only. | §4 |
| Scope | D16: every tracked code tree outside `crates/reify-audit/` — crate Rust sources, tests, benches and build scripts; every `.ri` under `crates/`; the shell and Python of `scripts/` and `tests/infra/`; `hooks/`; the GUI's TypeScript and Rust. | §5 |
| `docs/` | Excluded permanently. | §5 |
| Residual | A ratchet ledger, `crates/reify-audit/plinecite-baseline.txt`, settled by `check()`. | §6 |
| Severity | One-directional: `line-cite` and `scope-empty` High; `stale-baseline-entry` and `allow-missing-reason` Medium. | §7 |
| Consumer | The merge gate `tests/infra/test_reify_audit_plinecite.sh`; opt-in `/audit --pattern PLINECITE`. Not in the default sweep, not in the docs-truth sweep. | §8 |
| Escape hatch | Same-line `plinecite:allow — <reason>`; a reasonless marker is itself reported. | §4 |
| Merge-time gate | Built by #8822 (S24 ο, which subsumed the agent-followup #8509): a ledger ratchet that reds on new debt only. A moved file's rows are carried by `plinecite-baseline-gen --rename`. | §7 |
| Invariant | INV-DOC-1, whose home is its `docs/invariants.md` row; `docs/legibility/design-invariants.md` carries its census row. | §7 |

## 3. Syntactic, not semantic

A semantic checker would resolve each cite's path and line and report only the
ones that no longer hold. It was rejected:

- **Path/range resolution passes the motivating defect.** `dimension.rs:1259`
  existed and was in range; it pointed into an unrelated assert. On docs, the
  same check scored `kernel-seam-contracts.md` 6/6 clean while 37 of its 47
  anchors had drifted. "The line exists" is not "the line is the one meant".
- **Most cites cannot be resolved at all.** They name a bare filename
  (`cache.rs`, `lib.rs`, `kernel.rs`), and several crates ship each of those.
- **Anchor-token resolution needs an ad-hoc parser** of which symbol the
  surrounding prose means. That is matcher hardening, the path 593aaeb4f0
  rejected when it deleted #5856's guard: each new spelling evades the next
  matcher.
- **Syntactic matches the remedy.** The repo keeps converging on de-numbering
  (#2450, #5837, 7018e270a5, the canonical memory topic above). A hard cite is
  the defect whether or not it is stale today, because nothing will tell
  anyone when it goes stale. Its only "false positives" are deliberate dated
  cites, and those take the escape hatch.

## 4. Grammar (normative)

- A **comment line** is a line of `source_shape::CodeView`, built under the
  file's `CommentSyntax` (§5), whose code view is blank and whose comment view
  is not. Under the `//` syntax (Rust, Reify, TypeScript) that covers `//`,
  `///`, `//!` and block-comment lines: a `/* … */` line, and every line inside
  a block opened on an earlier line. Under the `#` syntax (shell, Python, the
  extension-less hooks) it covers `#` lines at any indent. Cites and allow
  markers are read from the comment text alone.
- **Multi-line string literals and heredocs are read line by line.**
  `CodeView` carries block-comment depth across lines but no string state, so
  every interior line of a multi-line string literal or heredoc is read as a
  line of its own. Such a line that opens with a comment leader is a comment
  line, and a cite on it is in grammar. That covers a `// …` line inside a
  Rust `"…"` or `r#"…"#` source fixture, a TypeScript template literal or a
  Python triple-quoted string, and a `# …` line in a shell heredoc body. The
  seeded ledger holds rows of this shape, such as the cites inside the
  `BOTH_MINTING_SITES` raw-string Reify fixture of
  `instance_path_underdetermined_e2e.rs`. A cite in fixture data is settled
  like any other: name the symbol, or put `plinecite:allow — <reason>` on the
  fixture line itself.
- A **cite** is a stem of bytes `[A-Za-z0-9_./-]` ending in a word byte, then
  one of the nine target extensions `.rs .ri .sh .py .ts .tsx .toml .yaml
  .yml` (`plinecite::TARGET_EXTENSIONS`, a closed set), then an optional
  ` esc-<digits and hyphens>` anchor, then one lead-in from the closed set
  `:`, `:~`, ` ~`, ` (~`, ` line `, ` lines ` (`plinecite::LINE_NUMBER_LEADS`),
  then a digit. Each lead-in is matched literally, so the digit must follow it
  directly; and the lead-in must follow the extension directly, so `.ts`
  never reads a `.tsx` cite.
- The **reported token** is verbatim, from the stem's start through the first
  digit run: `cache.rs:617-621` is reported as `cache.rs:617`, and
  `entity.rs (~2726-2790)` as `entity.rs (~2726`. Re-spelling a cite is
  therefore new debt, exactly as re-numbering is (§6).
- **The lead-in set is closed.** A lead-in joins it only on a measured live
  instance in scope. #9188 admitted the five spelled ones on the instances
  §5 records.
- A bare `esc-<id>` anchor with no line number is legal and is not a cite.
- A same-line `plinecite:allow — <reason>` exempts that line. The marker
  grammar is the crate's shared one (`scan_util::allow_marker_body`). A marker
  with no reason exempts nothing and is reported as `allow-missing-reason`.

**Out of grammar, by design:**

- the prefix prose form, `line N of foo.rs`;
- spellings with no measured live instance: `foo.rs, line N`, `foo.rs (line N`,
  `foo.rs line ~N`, `foo.rs L12`, `foo.rs ~ N`;
- a bare parenthesised number, `foo.rs (N)`, which the corpus uses for counts
  (`beam.rs (2)`), not lines;
- a cite whose digits wrap onto the next line;
- a cite inside a single-line string literal, including the 15
  assertion-message cites measured in scope, and a line of a multi-line
  literal or Python docstring that does not open with a comment leader, which
  the file's syntax reads as code (an interior line that does open with one
  is in grammar, above);
- trailing comments, a comment after code on the same line. Reading only
  lines with no code also guards against lexer mismatch: the `//` syntax lexes
  literals as Rust does, so a TypeScript single-quoted string such as a URL can
  lex as a comment start. On its own line that is harmless, because the line
  carries code and the grammar never reads it. A block opened that way could
  carry onto later lines; at #8822 every ledgered row was checked to sit on a
  line that opens with a comment leader, so none did;
- targets outside the nine; the measured `.js`, `.h` and `.cpp` cites point at
  external code.

PLINECITE **reports**; it never **certifies** a file free of line cites. A
clean run means no in-grammar cite was found, nothing more. Hardening the
matcher to close these gaps is rejected for the reason 593aaeb4f0 gives.

The spelled lead-ins are not that hardening. 593aaeb4f0 rejected an
open-ended matcher behind a gate, where each new spelling evades the next
matcher. The lead-in set is closed, each member is admitted on a measured live
instance, and the lane stays report-only. #9188 admitted the set because,
without it, S23's ledger burn-down (`docs/prds/v0_6/prose-rehoming-and-symbol-citations.md`
D1, whose done-state is "no ledger row under the leaf's paths") could reach
done with these cites still in place.

## 5. Scope

`plinecite::scanned_syntax` is the single boundary (D16, #8822). It decides
both whether a tracked file is read and which comment syntax it is read in, so
no file is ever in scope without a syntax; `plinecite::in_scope` is its
`is_some()`. The syntax is `source_shape::CommentSyntax::for_path`'s, except
that an extension-less child of `hooks/` (`pre-commit`, `pre-merge-commit`,
`project-checks`, `reference-transaction`) is a shell script and reads as `#`.
That fact belongs to PLINECITE's scope, so `for_path` stays path-only and is
not taught to read shebangs.

| Tree | In? | Syntax | Why |
|---|---|---|---|
| `crates/<crate>/{src,tests,benches}/**.rs`, `crates/<crate>/build.rs` | in | `//` | `src` is #5874's widening, where the growth in §1 is. Tests, benches and build scripts came in with D16: a test's dated-evidence cite (such as the Citation-convention header in `objective_seed_parking_triage.rs`) is ledgered debt or takes `plinecite:allow`. |
| `crates/**.ri` | in | `//` | The stdlib (the v1 pilot, shipped stdlib that users read), `.ri` under a crate's `src/`, and crate test fixtures. |
| `scripts/**.{sh,py}`, `tests/infra/**.{sh,py}` | in | `#` | D16 (#8822 subsumed #7302). |
| direct children of `hooks/` | in | `#` | D16. Nested `hooks/` paths stay out. |
| `gui/src/**.{ts,tsx}`, `gui/src-tauri/src/**.rs` | in | `//` | D16. `gui/src-tauri/build.rs`, the sandbox helpers and `.js` stay out. |
| `crates/reify-audit/` | out | — | The detector's own docs and fixtures would self-match, and its 48 hits are fixture-provenance records of the form "real shape: X:N". This mirrors `ptodo::ALLOWLIST_PREFIXES`. |
| `docs/` | out, permanently | — | Forensic point-in-time records. De-staling one falsifies it. |
| `examples/`, `tests/prd-gate/` fixtures, `crates/*/examples/`, other trees | out | — | Non-stdlib `.ri` de-numbering outside `crates/` is owned by #8305. |

**Widening re-derived.** The widening was specified against a design that did
not yet exist. Re-checked with the detector in hand, the design is the one
#5874 assumed: a syntactic scan that is cheap over the whole tree and needs no
per-crate knowledge. So the widening is still warranted. It also catches cites
into trees that no longer exist, such as the deleted `crates/reify-types`.

**Measured surface at 12d47d8429:**

| Measure | Value |
|---|---|
| stdlib comment cites | 7 in 3 files |
| `crates/*/src` comment-leading cite lines, all crates | 918 in 190 files |
| … excluding `crates/reify-audit/` | 870 lines, 885 cites, 737 distinct (path, cite) pairs, 185 files |
| Scanned corpus | 583 files, 35 MB |
| Cited extensions | rs 828, ri 57, js 30, h 16, cpp 11, md 4 |
| Trailing-comment and block-comment cites | 0 |
| Assertion-message string cites | 15 |
| `.ri esc-<id>:<n>` cites anywhere | 0; #5861 removed the last one, and the form stays in the grammar |

**Measured at landing** (the #6935 branch over main 4a0d1687df, 2026-10-14):

| Measure | Value |
|---|---|
| Seeded ledger rows | 742: 735 `crates/*/src` (path, cite) pairs, 7 stdlib pairs |
| Citing files | 186 (183 `crates/*/src`, 3 stdlib), in 22 crates |
| Re-seed after #8528 de-numbered 2 cites | shrink-only: 2 rows dropped, 0 admitted |
| `reify-audit --pattern PLINECITE`, real tree | 0 findings, exit 0 |
| Shrink-only regeneration over the seeded ledger | byte-identical |

**Measured at #9188** (main 8113685867, 2026-10-24), the lead-in widening:

| Measure | Value |
|---|---|
| Rows admitted by the spelled lead-ins | 28: ` ~` 16, `:~` 7, ` (~` 2, ` lines ` 2, ` line ` 1 (19 in reify-compiler) |
| … sample tokens | `entity.rs (~2145`, `entity.rs:~631`, `graph.rs ~429`, `lib.rs line 444`, `kernel.rs lines 178` |
| False positives | 1, `parts.ri line 0` in reify-lsp `server.rs` (an LSP position a test asserts), settled by `plinecite:allow` |
| Carried-over colon rows, un-ledgered on the base after a file move | 2: kernel-occt `lib.rs` → `op_args.rs`, reify-lsp `references.rs` → `references/cross_file/tests.rs` |
| Stale rows dropped, the same set any regeneration on the base drops | 32 |
| Ledger rows after `--admit-new` | 737 (the same run with the base's grammar writes 709) |
| Shrink-only regeneration over the written ledger | byte-identical; 0 stale, 0 new debt |

**Measured at #8822** (the #8822 branch over main 1b330a2319, 2026-12-16), the
D16 widening, seeded once with `--admit-new` as grandfathered debt (R1) that
S23 burns down:

| Scope arm | Ledger rows | Files | Admitted by the seed |
|---|---|---|---|
| `crates/*/src` `.rs` | 527 | 144 | 2 |
| `crates/*/tests` `.rs` | 781 | 265 | 781 |
| `crates/*/benches` `.rs`, `crates/*/build.rs` | 0 | 0 | 0 |
| `crates` `.ri`, stdlib | 7 | 3 | 0 |
| `crates` `.ri`, other | 3 | 3 | 3 |
| `scripts` `.sh` / `.py` | 46 / 0 | 15 / 0 | 46 / 0 |
| `tests/infra` `.sh` / `.py` | 169 / 0 | 58 / 0 | 169 / 0 |
| `hooks/` | 0 | 0 | 0 |
| `gui/src` `.ts` / `.tsx` | 146 / 14 | 20 / 9 | 146 / 14 |
| `gui/src-tauri/src` `.rs` | 49 | 7 | 49 |
| **Total** | **1742** | **524** | **1210** |

| Measure | Value |
|---|---|
| Ledger before the seed | 544 rows; 532 kept, 12 dropped as stale (cites already gone at the base) |
| Admitted rows on a line that does not open with a comment leader | 0 (checked row by row) |
| `reify-audit --pattern PLINECITE`, real tree, after the seed | exit 0 |
| Shrink-only regeneration over the seeded ledger | byte-identical; 0 stale, 0 new debt |
| `real_repo_plinecite_smoke` alone, debug build | 10.4 s |
| `tests/infra/test_reify_audit_plinecite.sh`, including the release rebuild its freshness guard ran | 82 s |

## 6. Residual ledger

About 740 pre-existing cites (exact, dated counts: §5's landing table) span
about 185 files in 22 crates. Sweeping them is per-site symbol research across many
modules, out of scope here and lock-hostile. Reporting them raw would bury
every new cite under hundreds of old ones. So the residual is a ratchet
ledger, `crates/reify-audit/plinecite-baseline.txt`:

- **Row grammar:** `<path> :: <cite>`, one per line, for example
  `crates/reify-eval/src/cache.rs :: engine_eval.rs:3884`. The separator is
  the first ` :: `, because a path has no spaces and a cite can (an esc anchor,
  ` ~`, ` line `).
- **Why (path, cite), not a per-file count.** The cite's target number is part
  of the row, so re-pointing a stale number is reported as new debt.
  Re-numbering is not the fix; naming the symbol is. Under a per-file count, a
  swap of one cite for another would be invisible.
- **Why the citing line's own number is not in the row.** The row survives
  code motion: adding a line above the comment does not churn the ledger.
- **Shrink-only generator.** `plinecite-baseline-gen` only drops stale rows by
  default; `--admit-new` is the only way to grow the ledger, and every row it
  adds must be justified in review.
- **Moved files.** A row is keyed by its citing file's path, so a `git mv`
  turns that file's rows stale and its cites into new debt.
  `plinecite-baseline-gen --rename <old>=<new>` (repeatable, one per moved
  file) re-keys the committed rows keyed by exactly `<old>` before the
  settlement, so the shrink-only default, `--admit-new` and `--write` then run
  unchanged. Each pair is checked on both sides, and refused (exit 2, nothing
  rendered) when it re-keys no committed row (a wrong `<old>`: a typo or a
  reversed pair) or when no live cite matches any row it carried (a wrong
  `<new>`: a typo, or an untracked or out-of-scope file, whose rows the
  shrink-only default would otherwise drop as stale). The flag is a lane
  option of the shared
  `ratchet_ledger::regenerator` driver; PDOCCOVER, whose rows are not
  path-keyed, does not offer it.
- **Settlement.** `check()` reports new debt, stale rows
  (`stale-baseline-entry`), reasonless allow markers, and an empty scope. An
  untracked ledger is inert. A degenerate tree, where no tracked file is in
  scope, is refused, so a failed `git ls-files` can never render an empty
  ledger or a vacuous clean run.
- **The set algebra is shared.** Kept, new and stale are
  `crate::ratchet_ledger::Ledger`, the same type PDOCCOVER settles with.
- **No Rust test pins a real-tree count or freshness.** The corpus is debt
  meant to shrink to zero, so a floor is a time bomb, and a freshness
  assertion in this crate's tests would red them on any comment edit anywhere
  (the class `baseline_report_freshness.rs` records). The committed ledger is
  pinned there only to be tracked and in generated form. The one real-tree
  check is the infra gate's ratchet (§7), and it is one-directional: it reds
  on new debt only, so a de-numbering elsewhere, which only leaves a stale
  row, never reds it.

## 7. Severity and enforcement

**The gate is a merge-time ledger ratchet** (#8822, D16 and §5.8 of the S24
program). A hard cite is a finding in the very diff that writes it, so the
place to stop one is that diff's merge. `tests/infra/test_reify_audit_plinecite.sh`
runs `reify-audit --pattern PLINECITE` over the candidate tree and requires
exit 0. `run_all.sh` discovers it, and the merge role runs the infra suite
wholesale after its release pre-build of reify-audit, so it runs on every
merge. Its hermetic matrix (`test_reify_audit_plinecite.py`) pins the
cross-language, stale-row and moved-file cases (B17).

**Severities, one home (`plinecite::severity`).** The CLI's exit code is the
High count:

| Kind | Severity | Why |
|---|---|---|
| `line-cite` | High | New debt: a cite the ledger lacks reds the merge. |
| `scope-empty` | High | A tree the gate never read must not pass it (PDOCCOVER's census-empty precedent). A real tree never hits it. |
| `stale-baseline-entry` | Medium | Burn-down never reds. A stale row absorbs nothing, and the default regeneration drops it. |
| `allow-missing-reason` | Medium | A reasonless marker exempts nothing, so any cite on its line is already a High `line-cite`; High here would red the same line twice. |

**Why one-directional.** Reds on stale rows would make every de-numbering,
anywhere, red the next merge that touches nothing near it: the misattributed
blame §6 refuses. Only growth is the defect.

**Why `--rename`.** A moved file's cites are byte-identical debt under a new
path. Without a carry, the only way through the gate would be `--admit-new`,
which would let unrelated new debt ride along. The `line-cite` detail quotes
the exact command with the citing path filled in, so the remedy is one paste.

**The displacement concern, answered by R1.** 593aaeb4f0 removed a *gating*
substring line-cite test because a decline-only grammar pressures authors into
out-of-grammar spellings, such as `line 12 of foo.rs`, which nothing reports.
The gate reds only new debt; the existing debt is ledgered as grandfathered
(R1) and burned down by S23 with symbol cites, not re-spellings. The lead-in
set stays closed and grows only on a measured live instance (§4), so a
displacement spelling that shows up in practice is admitted rather than
chased.

## 8. Consumers

- **The merge gate**, `tests/infra/test_reify_audit_plinecite.sh` (§7): the
  enforcement point. It holds the High count at zero on `main`.
- **`/audit --pattern PLINECITE`**, opt-in. Routing, follow-up grouping and
  dedupe live in `.claude/skills/audit/references/severity-routing.md`.
- **Not the default sweep.** The merge gate already holds new debt at zero,
  so a default-sweep slot would only repeat its verdict as follow-up-task
  traffic. Every other structural lane is opt-in too.
- **No task-tier selector yet.** A branch-tier run would let a task lane fail
  fast instead of at its merge, but a selector is a verify-pipeline change with
  its own drift guards and a third copy of the scope predicate; it is
  separate work, #12184.
- **Not the docs-truth sweep.** `docs/notes/docs-truth-sweep.md` admits only
  detectors whose findings arise *outside* the doc's own diff. A syntactic
  cite is a finding in the diff that writes it, and PLINECITE's corpus is
  source comments with `docs/` excluded. It is merge-gate-shaped, not
  sweep-shaped.

## 9. Relation to siblings

- **PCITE** (#6233, landed by #6931) checks that a capability manifest's
  `grep:` evidence names a symbol that exists. PLINECITE checks that source
  comments do not cite by line. Same report-only shape and finding
  conventions.
- **PPRDSTATUS** (#6346, landed by #6932) checks PRD status prose against the
  task graph. Disjoint corpus.
- **The docs-truth sweep** (#6347) aggregates prose-doc detectors. PLINECITE is
  excluded on its membership criterion (§8).
- **#7302**, the semantic `path:LINE` guard, was cancelled. #8822 subsumed
  it with a syntactic widening rather than the semantic design §3 rejects.
- **#8305** de-numbers the stdlib residual and non-example `.ri` files. Its
  stdlib rows leave PLINECITE's ledger as stale rows when it lands.

## 10. Follow-ups

- The merge-time ratchet gate, the widened scope and cite targets, and
  `--rename` landed with #8822.
- The ledger shrinks as S23 de-numbers cites; regenerate it with the default,
  shrink-only generator.
- A task-tier selector that runs the gate on a task lane before its merge
  (§8) is #12184, filed as a follow-up of #8822.
