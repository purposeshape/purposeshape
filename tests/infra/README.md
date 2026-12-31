# tests/infra/

Shell meta-tests for reify's infrastructure scripts (`scripts/lib_portable.sh`,
`scripts/tree-sitter-generate.sh`, `scripts/test_pm_standardization.sh`, etc.).

## Auto-discovery

`run_all.sh` discovers through ONE predicate, `classification_discovered_set` in
[`run-all-classification-lib.sh`](run-all-classification-lib.sh): regular files
(symlinks followed) matching `test_*.sh` in this directory, minus
`test_helpers.sh`, sorted with `LC_ALL=C`. Every branch consumes it — the pool,
legacy `REIFY_RUN_ALL_POOL_DISABLE=1`, `REIFY_RUN_ALL_MEMBER_SUBSET` and
`--scope host-infra` — and so does the `REIFY_RUN_ALL_SUBSET_COUNT_ONLY` probe.
The member subset, the H3 exclusion and the host-exclusive bucket are filters
over its output, so native `test_*.py` discovery (#7445) is a change to that
one function. The adoption-ratchet row `inline-discovery-loop` holds
`run_all.sh` at zero code lines spelling a `test_*` glob (see "Adoption
ratchet" below).
To add a new meta-test, create `test_<name>.sh` — it will be picked up automatically
on the next `run_all.sh` invocation and in CI.

**Exception:** `test_helpers.sh` is a shared library, not a test runner.
It is excluded from discovery by exact name.

The executable bit is *not* required: every runner path invokes the file via
`bash <file>`.

### Member header: the `# run-all-bucket:` pragma

Every member (a `test_*.sh` the rule above discovers, so not
`test_helpers.sh`) declares how `run_all.sh` schedules it in its own header.
The header is one comment block starting on line 2, right after the shebang:

```bash
#!/usr/bin/env bash
# run-all-bucket: pool
# pool: temp fixtures and a private pool lock; no real CPU burn.
```

- Line 2 is `# run-all-bucket: <bucket>`, where `<bucket>` is one of the
  three below. S18 τ's `# guards:` line joins this same block when it lands.
- Any rationale for the bucket goes on the lines directly beneath it.
- There is **exactly one** pragma line in the first 20 lines. A second one,
  even an identical one, is refused, and so is a line past line 20.

The buckets:

- `pool` — hermetic; safe to run concurrently in `run_all.sh`'s
  host-global-bounded pool.
- `intra-run-serial` — mutates the invoking lane's own shared state (CoW
  `target/`, the working-tree parser.c); runs serially within one `run_all`
  invocation, though different lanes' serial groups may run concurrently.
  A failure gets one serial retry.
- `host-exclusive` — does real CPU burn, real cgroup delegation or real
  reflink-FS + cargo work, and gives wrong answers under concurrent host load.
  It runs serially on the hot path while `REIFY_RUN_ALL_EXCLUDE_HOST_INFRA` is
  unset, and moves to the `--scope host-infra` cold lane once that knob is
  `1`. Rationale: `docs/prds/run-all-host-infra-partition.md` §3.

Classify conservative-first, refine later: a member that might burn real host
resources starts `host-exclusive`, and a later task moves its hermetic part to
`pool` by editing that member's pragma. Refinement is not one-way: a pool
rescue that fails to converge under real host load goes back to
`host-exclusive` (task #4997 did this for `test_cpu_load_governance.sh`).

**It fails closed.** `scripts/check-infra-classification-manifest.sh` is
verify's first plan entry: it names every member without a valid pragma,
with the reason, and reds the plan before any compile. If one reaches
`run_all.sh` anyway, the runner records it as a named `FAIL` without running
it, and runs the rest. The grammar, the discovery predicate and the bucket
accessors live in `run-all-classification-lib.sh`; nothing stores the bucket
anywhere else, so the same-diff manifest-row rule (D8) is retired. The same
gate also reds a `run-all-spawn-weights.manifest` row that names no pool
member, so moving a weighted member out of `pool` fails at branch scope and
not only in the merge gate's full run.

**Fixture members.** A suite that runs `run_all.sh` on a fixture dir stamps
each fixture member through the lib, never by spelling the line: bash uses
`classification_stamp_bucket <bucket> <file>` or `mk_test_mock <path>
<exit_code> <bucket>` (run_all_test_preamble_lib.sh), and Python uses
`run_all_fixture.write_member(path, bucket, text)`.

### Python members need a `.sh` wrapper — `test_*.py` is NOT discovered

Discovery matches **`test_*.sh` only**. A `test_<name>.py` dropped in this
directory matches no glob, takes no bucket pragma, and is **never executed** —
it reads as coverage while asserting nothing, and no gate will tell you.
(`scripts/test_legibility_reify_config.py` is the live casualty: no wrapper, no
runner, red today.)

New infra tests are nevertheless authored in **Python** — see
[the migration policy](../../docs/notes/infra-test-bash-to-python-migration-policy.md)
for the rule, the evidence, and why pytest is never used. A Python member runs
via a thin `test_<name>.sh` wrapper:

```bash
assert "python3 is available" command -v python3
assert "test_<name>.py exits 0" python3 "$SCRIPT_DIR/test_<name>.py"
```

**The wrapper is the discovered file and the wrapper is what carries the
`# run-all-bucket:` pragma** — not the `.py`. Copy any of
`test_sn_gate.sh`, `test_prd_capability_check.sh` or
`test_prd_decompose_verify.sh`.

One thing a `.py` still drops out from under, `.sh`-scoped by construction:
the wall-clock upper-bound ratchet (`test_no_new_wallclock_upper_bounds.sh`),
task #7445. Making `test_*.py` discovery native — which would retire
this wrapper idiom — is task #7445.

**Moves are not authorship (D7).** New *assertions* are Python (stdlib
`unittest` + `.sh` wrapper + `# run-all-bucket:` pragma). A satellite that *receives*
existing bash blocks from an h14 partition stays bash: that is a
behaviour-preserving move, not new authorship, consistent with the policy's
"no scheduled mass migration". See PRD
`docs/prds/v0_6/run-all-runner-infra-harness.md` §3 D7 and the migration policy.

## Shared test helpers

All test files source `test_helpers.sh` for the `assert()` / `test_summary()`
pattern:

```bash
source "$SCRIPT_DIR/test_helpers.sh"

assert "my condition" test -f "$SOME_FILE"
# ...
test_summary   # exits 0 if all passed, 1 if any failed
```

## CI wiring

`run_all.sh` is wired into `dark-factory-orchestrator.yaml`'s `test_command` via:

```
if test -f tests/infra/run_all.sh; then bash tests/infra/run_all.sh; fi
```

This guard pattern matches the convention used for `tests/sync_comments_test.sh`.
The `sync_comments_test.sh` entry is kept separate because that script lives in
`tests/` (not `tests/infra/`) and is not auto-discovered by `run_all.sh`.

## Wall-clock upper-bound guard (`wallclock:allow`)

`test_no_new_wallclock_upper_bounds.sh` is a **static-grep regression guard**
(task #4848, PRD `infra-test-wallclock-deflake.md` T9).  It scans every
`tests/infra/*.sh` for wall-clock absolute-upper-bound assertions of the form:

```
assert "... within Ns ..." test "$elapsed_var" -le N
```

A line is flagged iff all of: (1) `assert`-wired, (2) upper-bound operator
(`-le` / `-lt`), (3) a genuine **time-measurement signal** — a time-suffixed
variable operand (`ELAPSED` / `_S` / `_MS` / `_NS` / `SECONDS`) **or** a
description lexeme (`elapsed`, `within Ns`, `duration`), (4) no inline
`wallclock:allow` escape.

Task #5257 tightened condition (3): bare description prose `wall` or `seconds`
alongside a literal or config-constant operand (e.g. a `-lt 3600` pass-level
ceiling extracted from `nextest.toml`) no longer matches — such a line carries
no time-measurement signal.  Only the lowercase `seconds` free-prose lexeme was
dropped; because bash `[[ =~ ]]` is case-sensitive the uppercase `SECONDS`
*variable suffix* is independent and retained, so a `$wait_SECONDS -le 30`
operand is still flagged.

### Opting out: `wallclock:allow`

If a generous anti-hang guard is **legitimately wall-clock** but
**non-flaky by design** (the test is discriminated by something other than
elapsed magnitude — e.g. exit code, stderr pattern, or a boolean marker),
annotate the asserting line:

```bash
assert "exits within 10s (generous anti-hang)" \
    test "$_ELAPSED" -le 10 # wallclock:allow — <reason>
```

The `# wallclock:allow` token on any physical line of the logical assert
tells the guard to skip it.  The reason should cite WHY the wall-clock
magnitude is load-safe (exit code, marker, etc.) so the exemption is
auditable.

**Current blessed survivors** (as of task #6247):
- `test_occt_flock_gate.sh` Tests 14 & 22: exit-75 + stderr pattern (`_ELAPSED*` operand)
- `test_find_uses_smoke_runner.sh` ARM A liveness guard: rc!=0 + the `E2E_SMOKE_LAUNCHER_DEATH phase=readiness` marker (`_t4_elapsed` operand). Since task #5596 this assert runs once per e2e smoke runner (six in total), all sharing that one operand name and annotation.
- `test_mesh_count_parity_smoke_runner.sh` liveness guard: rc!=0 + the launcher-death message (`_mcp_elapsed` operand)

Each retains its `wallclock:allow` escape: each carries a real `elapsed` /
`ELAPSED` time-measurement signal and is still (correctly) flagged.  The six
`nextest` / `occt` config-constant `-lt 3600` pass-level ceilings that task
#5257 de-annotated are **not** survivors — after the condition-(3) tightening
they carry no time-measurement signal and pass un-flagged without an escape.

Task #6247 removed `test_lane_x_flock.sh`'s `_ELAPSED18_MS` flock-timing
ceiling, which used to be the fourth entry: Test 18 now reads concurrency off
an interval log instead of off the clock, so it needs no escape.

**Nothing enforces this list** — the guard reads only the inline tokens, so the
list is refreshed BY HAND whenever an escape is added or removed.  `grep -rn
'wallclock:allow' tests/infra/*.sh` is the authority; this list exists to record
*why* each survivor is blessed, which the token alone cannot say.

## Bare holder-grace sleep guard (`holder-sleep:allow`)

`test_no_bare_holder_sleep_grace.sh` is the sibling static guard (task #6247,
PRD `infra-test-wallclock-deflake.md` D4).  Where the wall-clock guard flags an
*assertion* that reads the clock, this one flags a *fixed sleep standing in for
a barrier* — the idiom `sleep 0.2  # give holder time to acquire`.

That sleep guesses at a duration on both sides at once.  It can be **outrun**:
the holder is not holding yet, the code under test takes the uncontended path,
and the assertions about contention pass vacuously or fail for the wrong reason.
Where the holder is itself self-timed it can also be **overrun**: the grace eats
into the hold, so the contention window shrinks below what the assertions need.
`slot_holder_handshake_lib.sh` closes the first side with a causal barrier
(`holder_wait_until_held`, `holder_wait_for_marker`, or
`holder_wait_until_waiter_queued` when the contended party is a blocked
*waiter* rather than the holder) and the second with a test-released holder
(`holder_spawn_gated` / `holder_release`).

A `sleep <number>` statement is flagged iff it carries no `holder-sleep:allow`
token and either:

1. **lexeme** — its own inline comment, or the comment line directly above it,
   names what it is waiting for (`holder`, `grace`, `give ... time to`,
   `let ... acquire`).  The comment is the admission: the author knew what the
   causal event was and slept for a guessed interval instead of waiting for it.
2. **structural** — it falls within three lines after a backgrounded `flock -x`
   holder spawn with no loop keyword in between, which catches the same idiom
   stripped of its comment.

**A barrier's own poll loop is legal and is not flagged.**  A poll loop sleeps
between probes by construction; clause 1 needs an admission in a comment and
clause 2 exempts any window containing `while` / `until` / `done`, so every
barrier implementation — including `slot_holder_handshake_lib.sh`'s own — passes
un-flagged.  A self-timed holder body such as `( flock -x 9; sleep 45 )` is also
never a candidate: there the sleep is the HOLD, not a grace.

### Opting out: `holder-sleep:allow`

Annotate a deliberate survivor on the sleep line, or on the comment directly
above it:

```bash
sleep 0.3  # holder-sleep:allow — one-sided: the check below can only
           # false-FAIL, never false-pass, since the holder holds until killed
```

The reason should say why the fixed interval cannot produce a false PASS, so
the exemption is auditable.

**Current blessed survivors** (as of task #7359):
- `test_jobserver_balancer.sh` Block 19b: a kernel-reap grace after `kill -9`,
  not a holder handshake at all — nothing holds a lock across it.  It matches
  clause 1 on the lone word *grace*, which is exactly the lexeme over-reach the
  escape exists for.

**Nothing enforces this list**, for the same reason as `wallclock:allow` above:
`grep -rn 'holder-sleep:allow' tests/infra/*.sh` is the authority, and this
list is refreshed BY HAND whenever an escape is added or removed.

## Opt-in soak: seed lane-lock release (`REIFY_RUN_SEED_LANE_LOCK_SOAK`)

`test_seed_lane_lock_release_soak.sh` is the repeat-N characterization
instrument for `scripts/seed-warm-lane.sh`'s lane-lock release-at-exit
property (task #5705).  It runs in two layers:

- **Always** — a sub-second hermetic positive/negative control proving the
  `flock -n` probe primitive reports HELD on a held lock and FREE on a free
  one.  Sited *before* the opt-in gate, so it is never dead code.
- **`REIFY_RUN_SEED_LANE_LOCK_SOAK=1`** — drives N real seed invocations under
  `cpu_load_fixture.sh` contention (waiting for the load workers to be up and
  demonstrably burning CPU first, so the ramp is never measured as idle),
  probing the lane lock the instant seed's own parent exits, and prints one
  structured line:

  ```
  SEED_LANE_LOCK_SOAK held=<n> iters=<N> workers=<w>
  ```

  `REIFY_SEED_LANE_LOCK_SOAK_ITERS` sets N (default 50); workers are
  `min(nproc, 24)`.  Measured on a 32-core host: ~0.39s per iteration once the
  load is established, so the default is ~18s and `ITERS=200` ~78s.

The assertion is `held == 0` — a **count**, never an elapsed time, so it cannot
become one of the absolute wall-clock upper bounds the guard above rejects.

The mechanism, the argument for `flock -u` over `exec 8>&-`, and the measured
rates are **deliberately not repeated here**: they live in exactly one place,
the `LANE-LOCK RELEASE CONTRACT` block in `scripts/lib_lane_lock.sh`, the lib
seed acquires and releases the lane lock through.  Re-measuring is the whole
point of this harness, and a copy in this file would be one more site to update
in lockstep.

The permanent regression guards are hermetic and live in
`test_seed_warm_lane_lock.sh` — `Q4b`/`Q4e` (structural release marker) and `Q7b`
(an inherited FD 8 is never unlocked), plus **`Q4c`**, which forks a live
holder of a dup of seed's lane-lock FD 8 and asserts the lock reads back free
anyway; that last one is the only guard that fails if the release runs but has
no effect.  This soak is the instrument for re-measuring the rate if the
property ever resurfaces, which is why it is default-skipping and classified
`host-exclusive`.

## Repo-wide guard: a lock held across a detached fork

`test_flock_detached_fork_guard.sh` scans **every tracked shell script**
(`git ls-files -- '*.sh' 'hooks/*'` — 247 files today, including the
extension-less git hooks) and flags one shape: a script that acquires a `flock`
on a numbered FD **it opened itself**, forks a **detached** background child
(`... &`) downstream of that acquire, and never releases with an explicit
`flock -u <fd>`.  The child inherits the descriptor, so the lock outlives the
parent and the next consumer blocks on a holder that has already exited.

Zero offenders exist today.  The guard exists because the class has bitten
twice (2026-04-20 sccache/FD-9 wedge; 2026-07-28 `seed-warm-lane.sh`, fixed by
task #5705), and a static scan is the only thing that makes a third recurrence
loud instead of silent.  It is a **pure text predicate** — no stat, no network,
no host state — which is why it sits in the hermetic `pool` bucket.

**Two shapes are exempt, and both exemptions are structural rather than
allow-listed**, because flagging either would be actively harmful:

- **Foreground children.**  A parent that runs its child in the foreground
  holds the lock for exactly as long as the child runs and reaps it before
  exiting; telling it to release would push it to drop a lock it is still
  legitimately using.  Only a line whose *final effective token* is a bare `&`
  counts as a fork, so `"$@" 9<&-` (`scripts/lib_test_semaphore.sh`) can never
  enter the candidate set.
- **Inherited FDs.**  An unguarded `flock -u 8` where FD 8 came from the caller
  releases the **caller's** lock — strictly worse than the bug.  A candidate
  requires a *local* open, so a file that merely inherits the descriptor is
  never considered and the guard is incapable of advising a release it has no
  right to advise.  (Whence `scripts/seed-warm-lane.sh` installs its release
  trap *inside* the branch that acquired the lock, and `scripts/lib_lane_lock.sh`'s
  `lane_lock_release` is a no-op in any shell that did not acquire;
  `test_seed_warm_lane_lock.sh`'s `Q7b` pins that.)

The all-clear is only worth as much as the instrument, so three liveness
controls ship with it: a floor on the corpus size, membership checks for known
files in both trees, and a **mutation control** that deletes the one release
statement from the real `seed-warm-lane.sh` composed with the
`scripts/lib_lane_lock.sh` it sources, and demands the result flags — at full
scale, prose and all.  "Zero offenders" is therefore a measurement, not
the silence of a broken scan.

**SELF-MATCH SAFETY.**  The guard scans its own file.  Fixture bodies carrying
the offending shape are therefore assembled from shell variables at runtime and
written only into a `mktemp -d` dir, never emitted as literal source lines (the
same convention `test_no_new_wallclock_upper_bounds.sh` and
`test_reify_audit_ptodo.sh` use).  A dedicated assertion pins that the file
scans clean.

**Honest limitation.**  A file-local syntactic scan cannot follow FD provenance
across `source`.  `run_all.sh` holds the Lane-X FD 9 opened inside the sourced
`scripts/lib_lane_x_flock.sh` and forks pool workers with `) &`; it contains no
local open, so it is outside the guard's stated shape.  It is independently
safe — each worker runs `bash ... 9<&-` and closes with `exec 9>&-`.
`seed-warm-lane.sh` is the second instance: its lane lock is opened, acquired
and released on FD 8 inside the sourced `scripts/lib_lane_lock.sh`.  The
mutation control bridges that one by scanning the lib and seed concatenated,
the text `source` composes.  Chasing provenance across `source` in general
would need interprocedural analysis and would forfeit the host-independent,
no-stat property above.

The mechanism, the argument for `flock -u` over `exec 8>&-`, and the measured
held-after-exit rates are **not repeated here** — same reason as the soak
section above: they live in the `LANE-LOCK RELEASE CONTRACT` block in
`scripts/lib_lane_lock.sh`.

## Self-referential fd-probe guard (`fdprobe:allow`)

Inside `$(...)`, backticks or `<(...)`, fd 1 **is** the pipe bash uses to
capture the construct's output. So `$(readlink /proc/self/fd/1)` reads back
`pipe:*` whatever the probed process really inherited: `/proc/self` is the
`readlink` process itself, running inside the capture. `$BASHPID` spelled
*inside* the substitution expands to the substitution subshell's PID, so
`/proc/$BASHPID/fd/1` there is equally vacuous, as are the aliases `/dev/fd/1`
and `/proc/thread-self/fd/1`. Census origin: codebook entry
`entry-cand-20260818-22` — task #6219's Block V in
`test_seed_warm_lane_fd_hygiene.sh` measured a memory-prescribed probe reading
`pipe:*` unconditionally, fix or no fix. The correct idiom captures the PID
**outside** any substitution:

```bash
_pid=$BASHPID
fd1=$(readlink "/proc/$_pid/fd/1")
```

fd 0 and fd 2 are not flagged: a command substitution inherits them, so
`test_run_gui_scripts.sh`'s `$(readlink /proc/self/fd/0 ...)` probe is
correct. One caution the guard does **not** enforce: a probe must not redirect
the fd it reads — `$(readlink /proc/self/fd/2 2>/dev/null)` reads `/dev/null`.

`scripts/check-fd-probe-self-reference.py` flags a non-comment line on which a
path naming the current process's fd 1 sits inside such a span; its
`SELF_FD1` regex is the one list of spellings. The corpus is
`git ls-files -- '*.sh' 'hooks/*'`, shared with the flock guard above. A line
carrying `fdprobe:allow` is exempt.

**Scope, honestly.** Spans are line-local, so a `$(` split across lines is not
followed. Span ends are found by counting parentheses without regard to
quoting, so a quoted `)` truncates a span:
`$(echo ")"; readlink /proc/self/fd/1)` is missed. Not covered: a probe inside
a function whose *caller* wrapped it in `$(...)`, a probe reaching fd 1
through a pipeline or its own redirect, and bash embedded in `.py` files (a
line scanner cannot tell code from docstring). `/dev/stdout` is deliberately
not a `SELF_FD1` spelling: inside a substitution it is an idiomatic *write*
target (`$(curl -so /dev/stdout ...)`) that a spelling scan cannot tell from a
probe, so the vacuous `$(readlink -f /dev/stdout)` goes unflagged. The corpus
is code only: the machine-written mention corpus
(`docs/legibility/confusion-codebook.yaml`, `plans/confusion-census-*.md`)
quotes the banned spelling but is structurally outside it, so
`docs/legibility/landing-contract.md` §5 trigger 2 (a mention-corpus exclusion
plus a `--scope staged` selector) does not apply.

Premise, detection cases and the all-clear's liveness controls:
`test_fd_probe_self_reference.py`.

## Python helper scripts live in a private directory

`python3 <file>.py` puts the file's directory first on `sys.path`, and
Python's `FileFinder` re-lists a `sys.path` directory whenever its mtime has
changed. A helper minted as `mktemp /tmp/x_XXXXXX.py` therefore makes every
`import` re-list the shared `/tmp` (~275K entries, touched constantly by other
agents): seconds per helper run, which pushed `test_cpu_governance_config.sh`
past its 1200s `run_all.sh` budget (task #10282, esc-9886-1). A world-writable
directory on `sys.path` also lets any module planted beside the helper (a
`yaml.py`, say) shadow its imports.

Mint a private directory and give the helper a fixed name inside it, one that
is not an importable module's name:

```bash
_PARSE_DIR="$(mktemp -d /tmp/foo_parse_XXXXXX)"
trap 'rm -rf "$_PARSE_DIR"' EXIT    # or: _TMPDIRS+=("$_PARSE_DIR")
_PARSE_PY="$_PARSE_DIR/foo_parse.py"
```

`test_no_shared_tmp_python_helpers.sh` flags a non-comment `mktemp` that
mints a `.py` file (a template ending `.py`, or `--suffix=.py`) without `-d`,
whatever its base directory. The corpus is `git ls-files -- '*.sh' 'hooks/*'`,
the same pathspec the guards above scan (each spells out its own copy).

**Scope, honestly.** It reads one line at a time, so a `mktemp` call split
across lines is missed, and it sees only `mktemp`: a fixed-name write such as
`cat > /tmp/x.py` and Python-side `tempfile` use are not flagged. A call's
arguments end at the first `)`, so a template holding its own `$(...)`, as in
`mktemp "$(dirname "$x")/h_XXXXXX.py"`, is cut short and missed.

Premise, detection cases and the all-clear's liveness controls:
`test_no_shared_tmp_python_helpers.py`.

## Cited test-path resolution (`cited-test-path-baseline.manifest`)

`test_cited_test_paths_resolve.sh` guards a single contract: **prose that
names a `crates/<crate>/tests/**/*.rs` file must name a path that still
resolves.**  The `harness_<subsystem>/` consolidation moved test units
wholesale, and every doc comment, `.ri` prose block, corpus fixture and README
citing a moved unit went stale at once — commit `276d32f025` was a 123-file
manual cleanup with no gate behind it, so the next consolidation would reopen
the same hole.  This gate closes the root cause.

Derivation lives **only** in `cited-test-path-lib.sh`, which both the gate and
the baseline generator source.  The scan is **extension-agnostic by
construction** — there is no allowlist, just `git grep` over every tracked
file — because the stale citations measured when the gate was written spanned
8 extensions across `crates/`, `examples/`, `docs/`, `tests/`,
`tree-sitter-reify/`, `gui/` and `.claude/`.

### What is flagged

A cited path is reported when it is **not** a tracked file **and** its
basename resolves to some other tracked path under the **same crate's** tests
tree — i.e. the citation is *repointable*.  The record carries the suggested
target; when a basename resolves to more than one candidate the record is
marked `ambiguous:<N>` and lists them all, rather than guessing one.

**Scope limit, stated rather than left to inference:** a citation whose
basename resolves to *nothing* is **not** reported.  That covers a genuinely
DELETED test and synthetic fixture paths such as `crates/foo/tests/bar.rs`.
Repointing those is impossible and a guessed target would be noise, so they
are out of charter.  This gate does **not** tell you every citation is live —
only that no citation is stale *in the repointable sense*.

### What is excluded: mention, not use

A file is excluded from the scan when the citation shape appears in it as the
gate's own *subject matter* rather than as a reference a reader is meant to
follow — repointing a mention falsifies the record carrying it, so a finding
against one is never actionable.  The list lives in
`cited_test_path_exclusions()` and has two kinds of member: structural and
contingent.

The gate's own three artifacts (the baseline, the lib, the gate) are excluded
**structurally** — the baseline is ~300 rows each ending in a stale cited path,
so without exclusion regenerating it would fold it into itself.

`docs/legibility/confusion-codebook.yaml` is excluded **contingently**.  It is
dark-factory's agent-confusion registry; its `cause:` / `evidence_quote:` /
sighting `note:` fields record agents handed a path that did not exist, so the
stale path *is* the payload.  All 16 citation occurrences in it were measured
as mention-not-use when the exclusion was added.  **Re-audit trigger:** the
codebook's schema is open-world, and the v1 vocabulary its merger still admits
includes remediation-shaped `fix` / `fix_where` fields — unpopulated today, but
they *would* carry live references.  If either starts being written, revisit
the exclusion.  The vacuity floor cannot signal this for you: the codebook is
~0.83% of the citation corpus, far below anything the floor's bounds resolve.

`docs/notes/agent-build-settings-bench-census.jsonl` is excluded
**structurally**.  It is task 10169's census of agent cargo builds, an event log
written once from archived agent transcripts.  Each row records a past edit or
build event, so every test path in it is recorded payload: mention, not use.
Repointing a row would falsify the history it records, and the finding would
recur on every later test move, so it is never actionable.  Ruling: Leo,
2026-11-22, esc-10169-3.

### Fingerprint grammar

Baseline rows are `<containing-file> :: <cited-path>`.  Line numbers **and**
the suggested target are deliberately erased, so moving a citation within its
file — or a later change to where its basename resolves — does not spuriously
red the ratchet.  Same shape as `crates/reify-audit/ptodo-baseline.txt`.

### Regenerating the baseline

```bash
bash tests/infra/test_cited_test_paths_resolve.sh --emit-baseline \
    > tests/infra/cited-test-path-baseline.manifest
```

`--list` prints the live scan records (file, cited path, verdict, target)
human-readably without touching the manifest.

### The ratchet is ONE-DIRECTIONAL

The gate asserts `live ⊆ baseline` and nothing more.  Rows may be removed
freely as citations are repointed, and **removing a row never reds the gate** —
the manifest is a *shrinking grandfather list*, not a lockstep mirror of the
tree.  The converse (`comm -13`) is deliberately absent for the reason
`test_reify_audit_ptodo.sh` records for ptodo: asserting it turns every
citation fix into a red build, punishing exactly the cleanup the gate exists
to encourage.  The accepted cost is that a grandfathered row may sit in the
baseline indefinitely, with no forcing function to drain it.

### Two independent signals

The gate reports a **ratchet** and a **vacuity floor** as two separate
asserts, never collapsed into one.  `comm -23` can only ever say "no NEW
fingerprints", and the empty set is a subset of everything — so a regex typo
or a wrong repo root would leave the ratchet permanently and invisibly green.
The floor observes the **corpus** (index units and citation occurrences), never
the findings and never the baseline, and fails if the scan collapses toward
zero.  Its bounds are conservative lower bounds on *the instrument working*,
not targets for the tree.

## Adoption ratchet (`adoption-ratchet.manifest`)

`test_infra_adoption_ratchet.sh` counts the code lines matching each row's ERE
in [`adoption-ratchet.manifest`](adoption-ratchet.manifest) and reds only when
a count EXCEEDS its ceiling — one-directional, like the cited-test-path
ratchet. The row grammar lives in the manifest header. Measure with
`python3 tests/infra/adoption_ratchet.py`. Each extraction leaf of PRD
`docs/prds/v0_6/run-all-runner-infra-harness.md` adds its row at its
post-extraction count.

## Compiler namespace ratchet (`compiler-namespace-ratchet-baseline.txt`)

`test_compiler_namespace_ratchet.sh` holds reify-compiler's glob re-exports,
glob imports and crate-root re-export paths at an exact baseline, so each leaf
of PRD `docs/prds/v0_6/compiler-module-namespace.md` lowers its row in the same
diff. Contract: that PRD's §4 C7. The counters are `counters()` in
`test_compiler_namespace_ratchet.py`; the counting rules are the module
docstring of the engine, `source_count_ratchet.py`.

A new count ratchet picks its engine by shape: an exact two-way baseline over
Rust production code, skipping `#[cfg(test)]` child files, is
`source_count_ratchet.py`; a one-way ceiling over any path glob is
`adoption_ratchet.py` (above).

## Type walker adoption ratchet (`type-walker-ratchet-baseline.txt`)

`test_type_walker_adoption_ratchet.sh` holds the hand-written descent walkers
over `reify_core::Type` in every `crates/*/src` at an exact baseline. A counted
walker has a `Type::Projection { base, .. }` arm that opens with a call on
`base`, inline (`=> f(base`) or as a block's first statement (`=> { f(base`).
An arm that binds `member` too, or binds `base` under another name, is not
counted. That leaves out the transforming walkers (`unify`,
`substitute_type_params`, `normalize_type_guarded`, `Display`), which the PRD
puts out of scope (D-OOS-2). Contract: PRD
`docs/prds/v0_6/compiler-module-namespace.md` §4 C7 (INV candidate 5). The
member widens C7's inline-arm pattern to the block arm. The counter is
`COUNTERS` in `test_type_walker_adoption_ratchet.py`. A new walker over `Type`
uses `Type::children` / `Type::any_descendant` instead of restating which
variants carry inner types.

## Verify event channel

`REIFY_VERIFY_EVENT_LOG` names a JSON-lines file: the verify tree's structured
event channel (task 8685). Dark-factory allocates the path and exports it per
verify invocation (PRD D5). `scripts/verify.sh` is not edited; the variable
passes through its environment to `run_all.sh` and to every `slot_acquire`
caller. The contract and its consumer rules are PRD
`docs/prds/v0_6/run-all-runner-infra-harness.md` §4 (C1–C4). This section is
reify's working reference for it.

**Inert when unset**: no file is created, and the text output is
byte-identical with and without the channel.

### Writers

`scripts/lib_event_log.sh` is the one encoder (sourced-only). Its header is
the single home of the emitters' positional signatures and of the writer
contract: inert when unset, one line per record within `EVENT_LOG_LINE_MAX`
bytes, list fields fitted to that cap, never fatal.

- `run_all.sh` writes `run_start`, `member_start`, `member_finish`,
  `phase_finish` and `run_finish`, on every branch (pool, serial, member
  subset, `--scope host-infra`).
- `scripts/lib_slot_acquire.sh::slot_emit_timeout` writes `slot_timeout` for
  every finite-WAIT deadline in the verify tree, after its unchanged
  `@@REIFY_SLOT_TIMEOUT@@` text line. `emitter` is `slot_acquire`'s optional
  7th argument. It defaults to the basename of the file that called
  `slot_acquire` (`lib_test_semaphore.sh`, `cargo-test-occt-gated.sh`,
  `lib_lane_x_flock.sh`), and to `unknown` when there is no caller file (a
  `bash -c` body). `run_all.sh`'s pool worker passes `run_all_pool`.

The lib has a second sink, `EVENT_LOG_COPY_TO`: a path every record is also
appended to, held in a shell variable its caller never exports, so only that
shell and its subshells write it. `run_all.sh` moves
`REIFY_RUN_ALL_TIMING_OUT` (the per-step file `scripts/verify.sh` allocates for
the verify ledger) into it at startup and unsets the input. The step file
therefore holds the same records as the channel, the pool workers' soft
`slot_timeout` records included, whether or not the channel is set, and no
member inherits either path.

### Schema (v1)

Every record carries `"v":1`, `"ts_ns"`, `"pid"` and `"event"`. Any integer
or boolean field may be `null`; the lib header says when.

| `event` | Fields | Written by |
|---|---|---|
| `run_start` | `run_id`, `scope` (`all`/`host-infra`), `branch` (`pool`/`serial`/`subset`/`host-infra`), `discovered` | `run_all.sh`, once discovery is known |
| `member_start` | `member` (basename), `attempt` (1/2), `mode` (`capture`/`stream`) | `_ra_run_member` |
| `member_finish` | `member`, `attempt`, `rc`, `verdict` (`PASS`/`FAIL`/`FLAKY_PASS`/`SKIP`), `duration_ms`, `queued_ns`, `started_ns`, `ended_ns`, `fail_detail` (list), `fail_detail_omitted` | `_ra_record_result`, once per member; `_ra_record_subset_skip` for `SKIP` |
| `phase_finish` | `phase` (`pool`/`serial`/`retry` on the pool branch, `serial` on every serial branch), `started_ns`, `ended_ns` | `_ra_phase_finish`, once per phase, at its end |
| `slot_timeout` | `reason`, `slots`, `waited`, `disposition` (`fatal`/`soft`), `lock`, `emitter` | `slot_emit_timeout` |
| `build_cache` | `mode` (`canon`/`real_path`), `policy` (`shared`/`mixed`/`incremental`), `backend` (`shared`/`local_fallback`/`none`), `reason` (`""`, `store_unreachable`, `store_lost`, `store_not_configured`, `read_only_server`, `legacy_build_dir`, `canon_unavailable`), `hits`, `misses`, `write_errors`, `uncached_machine_flags`, `detached_server`, `store_attempts` (int), `wall_secs`, `cpu_secs` (number), `subcommand` (cargo's, or `""` for `exec`) | `scripts/canon_cache.py` through `event_log_emit_build_cache`, once per supervised outermost `scripts/canon_run.py` invocation (which ones: `docs/notes/sccache-key-path-sensitivity.md`) |
| `run_finish` | `discovered`, `failures`, `failed`, `flaky`, `skipped` (lists), `interrupted`, `names_omitted` | `run_all.sh`, once per run: whichever of the normal path, `_ra_on_term` and the worktree-gone exit 99 comes first |

The same `build_cache` line is appended to `<build dir>/.reify-canon-journal.jsonl`,
the invocation journal, whether or not the channel is set.

Two `build_cache` fields do not mean what their names suggest:

- `pid` is the pid of the short-lived shell that wrote the record, not the
  supervisor's, so nothing can be joined on it.
- `cpu_secs` is the processor time of every descendant of the invocation.
  When another tree's outermost invocation runs inside it (canonical-build-path
  boundary row 14), that tree's whole build is included, and that tree writes
  its own row too. A sum of `cpu_secs` over rows counts such a tree twice;
  `hits` and `misses` are not affected.

The `*_ns` fields are epoch nanoseconds on the `ts_ns` clock
(`event_log_clock_ns`). A `member_finish` times the attempt it reports, so a
retried member's record times its retry. `queued_ns` is set only for a pool
member's attempt 1: the moment its worker began waiting for a slot.
`duration_ms` is `(ended_ns - started_ns)` in whole milliseconds.

This leaf refines C2 in three places, and the refinements are contract:

- A `SKIP` record carries `attempt` 0, and `rc`, `duration_ms`, `queued_ns`,
  `started_ns` and `ended_ns` all null.
- `fail_detail` keeps the newest `_RA_FAIL_DETAIL_MAX` sanitized FAIL lines,
  each cut to the lib's `EVENT_LOG_DETAIL_ENTRY_MAX` and always valid UTF-8,
  and newer entries win when the line cap bites.
  `fail_detail_omitted` counts every line left out. The text FAILED-DETAIL
  block comes from the same bound, so no reader parses its omitted-count
  indicator line.
- `run_finish.failures` is always exact. `failed`, then `flaky`, then
  `skipped` are filled from one byte budget, so the kept names are a prefix of
  their concatenation. `names_omitted` counts the names left out, which means
  `failed` can be truncated to fit the cap while `failures` is not.

### Reader

The parser lives in `scripts/verify_events_lib.py` (stdlib only, safe under
`python3 -I`), which `scripts/verify-ledger.py` shares to fold a step file into
its record. `tests/infra/verify_events.py` is the CLI and query module over
it. Readers never parse JSON in bash.

```
python3 -I tests/infra/verify_events.py summary PATH
python3 -I tests/infra/verify_events.py query PATH [--event E] [--where K=V ...] [--count]
python3 -I tests/infra/verify_events.py wait PATH [--event E] [--where K=V ...] [--count N] --timeout S
```

`summary` prints `key=value` scalars, `query` prints matching records as JSON
lines, and `wait` exits 0 once enough records match or 1 when the timeout
passes. Imported, `verify_events_lib` offers `read_events(path)` (a frozen
`Events` with `records`, `skipped_lines` and `channel_present`) and
`first_run(records)` (the first run's own records, the fold the ledger and
verify's test-count tally share), and `verify_events` offers `select`, `summarize` and `wait_for` over it. The
parser applies C3 rule 1: a line that is not a v1 JSON object (it fails
`json.loads`, or its `v` is not the integer 1) is skipped and counted, and a
file with no `run_start` is "channel absent".

### Isolation (C4)

Members never see the variable: `_ra_spawn_member` runs every member under
`env -u REIFY_VERIFY_EVENT_LOG`. A deadline a member hits writes no record to
the parent channel, so every `slot_timeout` there comes from a process that is
not a member. A member that runs a nested `run_all.sh` and needs a channel
sets its own.

Nor does a member see the test-unit cache session verify may hand `run_all.sh`
(`DF_VERIFY_UNITS`, `DF_VERIFY_UNITS_SESSION`, `DF_VERIFY_UNITS_ON`,
`REIFY_TEST_UNITS_POLICY`): `scripts/run-test-unit.sh`, which starts it, or the
cache's client removes the four first.

### Copy-list consequence

`scripts/lib_slot_acquire.sh` sources `lib_event_log.sh` by a double-quoted
literal path, so the encoder is in `scripts/verify.sh`'s transitive source
closure (`verify.sh` → `lib_test_semaphore.sh` → `lib_slot_acquire.sh` →
`lib_event_log.sh`). `--print-plan` sandboxes are built by
`copy_list_preflight_lib.sh::copy_verify_sandbox`, which copies that derived
closure, so `lib_event_log.sh` arrives without a list edit.

## Assert behaviour, not source prose

An infra assertion's subject is something the code **does**: an exit code,
stdout/stderr, a constructed argv, files written, process state. It is never
the natural-language text of a script or test: a comment, header or docstring,
another test's description label, or the *absence* of phrasing or literals
that a past review round removed. Such a pin is wrong in both directions.
Rewording a comment reds the gate with no regression, and a real regression
outside the comment (a flag leaking into a non-comment string) stays green.
Census origin: `docs/legibility/confusion-codebook.yaml` entry
`entry-cand-20260813-12`.

**The tell** is a needle assembled from fragments (`'ex''it'`, `printf '%s'`
pieces, `_FRAG1`/`_FRAG2`) so the check does not match its own file. Split
literals *are* legitimate as the self-match-safety convention of a **construct
lint**: a lint whose subject has a runtime consequence, and whose hermetic
fixtures prove that it both flags and clears. This README's own guards are the
examples: the wall-clock upper-bound guard, the bare holder-grace sleep guard,
the lock-held-across-a-detached-fork guard and the self-referential fd-probe
guard. Split literals that pin prose, or the file's own edit history, are the
anti-pattern.

**Review feedback about a comment** is fixed in the comment, with no test.
Test-first applies to behaviour.

**A real guarantee visible only in source** is tested by driving the behaviour,
plus a hermetic fixture that must fail (a sensitivity pin). Worked example:
`test_sync_comments_grep.sh`'s sourcing-returns-control probe replaced a pin on
a Section 3 comment ("sourcing must stay non-fatal"). The comment pin could not
see a top-level `exit 0`, which would let every Section 3 assert pass
vacuously. The probe fails on it, and its `exit 0` fixture proves that.

**Scope.** The rule covers comments and prose inside scripts and tests. It does
not cover referential-integrity checks (`test_cited_test_paths_resolve.sh`) or
doc-truth gates over operator documentation (the E-SKILL/E-CLI rows of
`test_jcodemunch_index_units.sh`). Those are separate contracts.

## Whole-tree gates and unattended writers of `main`

Dark-factory's legibility jobs commit machine-written files straight to `main`,
unattended, so a `run_all.sh` pool gate that scans inert paths repo-wide must
exclude the machine-written confusion corpus
(`docs/legibility/confusion-codebook.yaml`) and needs a `--scope staged`
selector.  Why, and the existing instances:
[`docs/legibility/landing-contract.md`](../../docs/legibility/landing-contract.md)
§3; when to re-check them: §5.

## Signals ignored on entry (nohup, bare `&`)

A non-interactive bash cannot trap or reset a signal that was `SIG_IGN` when it
started: `trap '…' SIG` returns 0 and installs nothing, and `trap -p SIG` keeps
printing `trap -- '' SIG<SIG>`. The disposition is inherited by every
descendant. `nohup` ignores HUP, and a bare `cmd &` from a shell without job
control ignores INT and QUIT. `run_all.sh`'s own pool form `( … ) &` was
measured NOT to leak it (child `SigIgn` 0), so the gate is unaffected. An
operator or agent who backgrounds a sweep with `nohup` or a bare `&` is
affected. Diagnose with `grep SigIgn /proc/self/status`, where bit (sig−1) is
set per ignored signal: `…01` under nohup, `…06` under a bare `&`.

A suite that probes trap behaviour owns two jobs:

- **Construct** the disposition its probe child needs with
  `env --default-signal=SIG child` (GNU coreutils ≥ 8.31). Scope it to that
  child, never to the suite: a suite with HUP reset is killable by the very
  hangup it was nohup'd against.
- **Detect** the residual case in the probe itself (no reset on this host, or a
  wrapper that re-ignores it) and report a loud `SKIP`, never a contract `FAIL`.

Worked example of the construct half: `tests/infra/canon_run_fixture.py`'s
`AT_DEFAULT_SUPERVISED_SIGNALS`, the `env --default-signal` prefix its
supervised children run under. `set -m` (`test_with_jcodemunch_serve.sh`) is a narrower tool:
it avoids bash's OWN async-INT ignore for a child the suite launches, but
cannot undo a disposition the suite inherited. To background a sweep, use the
harness's own backgrounding or `( setsid cmd ) &`; a bare `setsid cmd &` still
ignores INT and QUIT (measured `SigIgn` `…06`).

## Cargo registry inputs: a verdict never depends on the cache

The rule (Leo, 2026-11-09): a verifying test passes or fails on the merits of
what it tests, whatever state the cache is in. A cache only makes things
faster; it is never part of correctness. A member that reads cargo with
`--offline`/`--frozen` therefore obtains those inputs itself, before its first
assertion, scoped like the read it feeds:

```bash
source "$SCRIPT_DIR/test_helpers.sh"
source "$SCRIPT_DIR/cargo_inputs_lib.sh"

_suite_fetch_cargo_inputs() {
    cargo_inputs_fetch --target "$host" --manifest-path "$REPO_ROOT/gui/src-tauri/Cargo.toml"
}
assert_infra_input "the registry holds the locked inputs" \
    "$CARGO_INPUTS_UNAVAILABLE_RC" _suite_fetch_cargo_inputs
```

Pass `--target <triple>` only when the read filters to one platform
(`--filter-platform`, `cargo tree --target`); an unfiltered `cargo metadata`
needs every target's crates and still fails after a host-only fetch.

**Classification.** `cargo_inputs_fetch` runs `cargo fetch --locked` and
parses cargo's output once, at the boundary:

- rc 0: the inputs are present (silent).
- cargo's output matches a known network/offline signature (`unable to update
  registry`, `download of … failed`, `offline mode (via`, …): the registry
  could not be reached. It prints a column-0
  `@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_fetch` line on stderr and returns
  `$CARGO_INPUTS_UNAVAILABLE_RC` (75).
- anything else, such as a stale lock (`cannot update the lock file … because
  --locked was passed`): a defect in the tree. It returns 1 and
  `assert_infra_input` records a FAIL. Unrecognised output defaults to FAIL so
  a tree defect is never hidden as infrastructure.

**The infrastructure verdict.** On 75, `assert_infra_input` ends the member
through `test_summary_infra_unavailable`: an assertion that already FAILed
wins (exit 1); otherwise it prints an `INFRASTRUCTURE:` line and exits 75
(EX_TEMPFAIL), with no FAIL line. Never a skip and never a FAIL.

**A cargo build killed by its own timeout.** A build a member bounds with
`timeout` and that is killed (exit 124) reached no verdict: a cold sccache or
target dir, or a wait on the build-directory lock, can push it past the bound.
That is the same infrastructure verdict: a column-0
`@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout` line on stderr, then exit 75.
It is never a SKIP (a vacuous pass) and never a FAIL.
`tree_sitter_test_lib.sh`'s `run_guarded_cargo_check` is the first user, through
`test_tree_sitter_build_rs.sh`. That member stops at the first such case,
because each timeout spends 300s of its 30m selective-infra wall, and an
assertion that already FAILed still wins.
A build that hangs on a real defect also reads as 75, on every run: the guard
prints the tail of cargo's output so a lock wait can be told from a hang.

**Why network is not a gate constraint.** `verify_env` sets no
`CARGO_NET_OFFLINE`, and the gate's own `cargo check` / clippy / nextest run
online and download on a cold registry, so a host with no network and a cold
registry already fails the gate's Rust steps. The member's job is to report
that case honestly.

**The cold pins need network on every run, even on a warm host.** The
in-suite cold pins (`test_run_gui_scripts.sh` Test 43 and
`test_affected_crates_lib.sh`'s cold-registry pin) each fetch from crates.io
into an empty private `CARGO_HOME`: ~432MB (host target) plus ~1.3GB (all
targets), about 1.7GB per run, paid again when run_all's serial retry reruns a
failed member. Before task 9993 neither member needed network once the shared
registry was warm. Now a host with no network and a WARM registry, or a
crates.io outage, ends each of them with exit 75 at its pin.
`test_affected_crates_lib.sh`'s pin sits mid-suite, so its later sections do
not run.

**run_all.sh still counts exit 75 as FAIL.** So until follow-up #10002 lands
(`RESULT:` and the event schema dark-factory reads), a network blip during a
cold pin reads as a gate FAIL rather than as INFRASTRUCTURE.

**Cost.** A warm `cargo fetch --locked` needs no network and takes 0.6-2s.
Measured cold (cargo 1.96): host target only, ~432MB and 18-38s; all targets,
~1.3GB and ~26s. `test_cargo_inputs_lib.py` pins the lib's classification and
runs every adopting member with an empty `CARGO_HOME` and
`CARGO_NET_OFFLINE=true`: each must stop at its fetch with exit 75.

## Files

| File | Purpose |
|------|---------|
| `run_all.sh` | Discovery runner — runs every member `classification_discovered_set` returns |
| `run-all-classification-lib.sh` | Shared library: the discovery predicate (`classification_discovered_set`), the `# run-all-bucket:` pragma grammar, its bucket accessors (`classification_bucket`, `classification_unclassified`), the remedy line the runner and the validator print (`classification_pragma_remedy`) and its one writer (`classification_stamp_bucket`) |
| `run-all-member-budget-lib.sh` | Shared library: runs one member under its wall-clock budget in a process group of its own (`member_budget_run`) and attributes a timeout (`member_budget_exceeded`) |
| `run-all-member-tmpdir-lib.sh` | Shared library: runs one member with a private, flock-leased TMPDIR that is removed when it exits (`member_tmpdir_run`), and removes the unleased ones a killed run left behind (`member_tmpdir_reap`); neither removes a dir a live process was started with as its TMPDIR |
| `run-all-spawn-order-lib.sh` | Shared library: orders the pool's member spawns by expected duration (`spawn_order`, `spawn_weights`, `spawn_weights_malformed`) |
| `run-all-spawn-weights.manifest` | Expected durations of the heavy pool members, read by `run-all-spawn-order-lib.sh` |
| `test_run_all_spawn_order.sh` | Tests the pool's spawn order: the lib, `run_all.sh` starting its pool heaviest-first, and the tracked weights file |
| `test_run_all_spawn_order.py` | Its stdlib-unittest body |
| `run-all-ledger-paths-lib.sh` | Shared library: where the flaky ledger (`run_all_flaky_ledger_path`) and the content-skip state (`run_all_skip_state_path`) live; with `REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1`, in the verify host's own main checkout, and `run_all_ledgers_main_checkout_unresolved` reports a knob that resolved none |
| `test_run_all_ledger_paths.sh` | Tests the ledger-path lib against a main checkout and a linked worktree of it |
| `test_run_all_ledger_paths.py` | Its stdlib-unittest body |
| `run_all_output_lib.sh` | Shared library `run_all.sh` sources: everything it prints inside one member's block (the sanitizer chain, header, replay, RESULT verdict), the Summary's FAILED-DETAIL block, the out file's fail-detail and times sidecars, and the result tallies the verdicts record (`failures`, `failed_names`, `flaky_names`, `member_subset_skipped`) |
| `run_all_lib_probe.py` | Shared helper of the run_all lib suites: `run_lib` sources one lib alone in a fresh `bash --noprofile --norc` under `set -euo pipefail`, with no run_all knob or shell-variable name in its environment (the "no lib reads a run_all.sh global" check) |
| `test_run_all_output_lib.sh` | Tests `run_all_output_lib.sh` alone: the sanitizer's application sites, fail detail and its bound, the sidecar writers and readers, the recorder's verdicts, tallies and member_finish records, and the block framing |
| `test_run_all_output_lib.py` | Its stdlib-unittest body |
| `run_all_flaky_ledger_lib.sh` | Shared library `run_all.sh` sources: the durable FLAKY ledger's append (`_ra_flaky_ledger_append`), the chronic-offender check (`_ra_flaky_chronic_check`) and its N/M window (`_ra_flaky_chronic_window`), every input passed as an argument |
| `test_run_all_flaky_ledger_lib.sh` | Tests `run_all_flaky_ledger_lib.sh` alone: the ledger line's fields on a task branch and outside a repo, the disable knob, fail-open writes, the chronic threshold and window, and the N/M resolution |
| `test_run_all_flaky_ledger_lib.py` | Its stdlib-unittest body |
| `run_all_content_skip_lib.sh` | Shared library `run_all.sh` sources: the content-addressed per-member SKIP engine (`_ra_skip_engine <infra-dir> <role> [member...]` -> decision lines + `_RA_SKIP_KEPT`) and its post-run state write (`_ra_skip_state_write [failed-name...]`); production-inert unless its two keys and a state path hold |
| `test_run_all_content_skip_lib.sh` | Tests `run_all_content_skip_lib.sh` alone over a fixture repo: the inert gate, the unresolved ledgers-knob warning, the storm-escape and self-heal, a content-clean skip, and a failed member's state write |
| `test_run_all_content_skip_lib.py` | Its stdlib-unittest body |
| `adoption_ratchet.py` | Adoption-ratchet engine and report CLI |
| `adoption-ratchet.manifest` | Adoption-ratchet rows (grammar in its header) |
| `test_infra_adoption_ratchet.sh` | Regression guard: no adoption-ratchet row exceeds its ceiling |
| `test_infra_adoption_ratchet.py` | Its stdlib-unittest body, driving `adoption_ratchet.py` |
| `source_count_ratchet.py` | Shared engine: counts line constructs in Rust production files against an exact baseline |
| `source_count_ratchet_fixtures.py` | Shared fixture for its suites: `ScratchRoot`, a per-test temp dir standing in for the repo root |
| `compiler-namespace-ratchet-baseline.txt` | Exact counts for the compiler namespace ratchet |
| `test_compiler_namespace_ratchet.sh` | Regression guard: reify-compiler glob re-exports, glob imports and crate-root re-export paths match their exact baseline |
| `test_compiler_namespace_ratchet.py` | Its stdlib-unittest body, driving `source_count_ratchet.py` |
| `type-walker-ratchet-baseline.txt` | Exact count for the type walker adoption ratchet |
| `test_type_walker_adoption_ratchet.sh` | Regression guard: hand-written descent walkers over `reify_core::Type` (a `Projection` arm opening with a call on `base`) match their exact baseline |
| `test_type_walker_adoption_ratchet.py` | Its stdlib-unittest body, driving `source_count_ratchet.py` |
| `test_helpers.sh` | Shared library: `assert()` and `test_summary()`, plus the infrastructure verdict `assert_infra_input()` / `test_summary_infra_unavailable()` |
| `cargo_inputs_lib.sh` | Shared library: `cargo_inputs_fetch`, a suite's locked cargo inputs classified as present, unavailable (75) or a tree defect |
| `test_cargo_inputs_lib.sh` | Tests `cargo_inputs_lib.sh` and that every member sourcing it stops at its fetch on a cold, offline registry |
| `test_cargo_inputs_lib.py` | Its stdlib-unittest body |
| `cited-test-path-lib.sh` | Shared library: cited-test-path scan, resolve and fingerprint derivation |
| `cited-test-path-baseline.manifest` | Grandfather baseline for the cited-test-path ratchet |
| `test_cited_test_paths_resolve.sh` | Regression guard: prose citing a `crates/*/tests/**.rs` path that no longer resolves |
| `test_fd_probe_self_reference.sh` | Regression guard: a /proc probe of the current process's fd 1 inside a command substitution (reads the capture pipe) |
| `test_fd_probe_self_reference.py` | Its stdlib-unittest body, driving `scripts/check-fd-probe-self-reference.py` |
| `test_manifest_fixture_citations.sh` | Regression guard: a capability-manifest fixture citation not in resolvable full-path form |
| `test_manifest_fixture_citations.py` | Its stdlib-unittest body, driving `scripts/check-manifest-fixture-citations.py` |
| `test_no_shared_tmp_python_helpers.sh` | Regression guard: a helper `.py` minted as a bare mktemp file (puts a shared temp dir on sys.path) |
| `test_no_shared_tmp_python_helpers.py` | Its stdlib-unittest body |
| `test_flock_detached_fork_guard.sh` | Regression guard: a locally-opened flock FD held across a detached `&` fork with no `flock -u` release |
| `test_no_new_wallclock_upper_bounds.sh` | Regression guard: static-grep for new wall-clock upper-bound asserts |
| `test_npm_ci_hardening.sh` | Tests npm ci guard conventions in dark-factory-orchestrator.yaml |
| `test_portable_sha256.sh` | Tests `portable_sha256()` from `scripts/lib_portable.sh` |
| `test_portable_timeout.sh` | Tests `portable_timeout()` from `scripts/lib_portable.sh` |
| `test_release_mode_in_test_command.sh` | Tests dark-factory-orchestrator.yaml runs cargo test --release for release-only tests |
| `test_run_all.sh` | Tests `run_all.sh`'s discovery, exit-code aggregation, Summary/FAILED output and spawn hygiene across every branch |
| `run_all_test_preamble_lib.sh` | Shared library: the preamble `test_run_all.sh` and its satellites source (paths, flaky-ledger isolation, tmpdir cleanup, `run_all_test_require_inputs`, `mk_test_mock`, `events_count`) |
| `test_run_all_pool.sh` | Tests `run_all.sh`'s H2 concurrent pool: concurrency, partition, output contract and order, the PSI soft-gate, the H3 host-infra exclusion, retry-once's negative directions and the Phase-1 throttle, fork-EAGAIN degrade and heartbeat |
| `test_run_all_host_infra.sh` | Tests `run_all.sh --scope host-infra`: the exact host-exclusive set, its failure contract, Lane-X single-flight, the exactly-once partition and scope validation |
| `test_run_all_flaky.sh` | Tests `run_all.sh`'s serial retry-once of a failed pool or intra-run-serial member and the durable FLAKY ledger |
| `test_run_all_markers.sh` | Tests `run_all.sh`'s clock-stop reason marker on a pool slot wait, its partial FAILED/INTERRUPTED markers on SIGTERM and the INTERRUPTED-worktree marker |
| `test_run_all_subset.sh` | Tests `run_all.sh`'s member-subset knob, subset clock-marker sanitization, FAIL-detail re-emission and the count-only probe |
| `test_run_all_test_preamble_lib.sh` | Tests `run_all_test_preamble_lib.sh`: paths beside the lib, the private ledger export and its removal, `run_all_test_require_inputs` |
| `test_run_all_test_preamble_lib.py` | Its stdlib-unittest body |
| `test_setup_worktree_debug_port.sh` | Tests `allocate_free_port()` and `scripts/setup-worktree-debug-port.sh` |
| `test_sync_comments_grep.sh` | Tests `sync_ref_helpers.sh`'s fn-existence regex and the POSIX portability of both scripts' grep calls (Sections 1-2), and `tests/sync_comments_test.sh`'s `extract_fn`, its guards and its end-to-end run on fixture trees (Sections 3-4) |
| `test_sync_ref_helpers.sh` | Tests `sync_ref_helpers.sh`: `assert_sync_ref_exists`'s verdicts on fixture SYNC comments, and that a failed source leaves the caller's shell alive |
| `test_test_helpers.sh` | Tests `test_helpers.sh`'s `assert()`, `test_summary()` and infrastructure verdict helpers |
| `test_test_helpers_warm_lane.sh` | Tests `test_helpers.sh`'s warm-lane isolation facility: `init_isolated_lane_root` / `make_isolated_lane`, the shared-trash recorder and checker, and the litter guard with its liveness control |
| `tree_sitter_test_lib.sh` | Shared library of the tree-sitter members: the `ts_case` / `ts_run_cases` runner (per-case cleanup, the #10144 build-input mtime guard, stop at the first INFRA case) and `run_guarded_cargo_check` |
| `test_tree_sitter_test_lib.sh` | Tests `tree_sitter_test_lib.sh`'s runner, guard and cargo adapter |
| `test_tree_sitter_test_lib.py` | Its stdlib-unittest body |
| `test_tree_sitter_pipeline.sh` | The tree-sitter pipeline's place in `verify.sh`'s plans (generation, the freshness leaves' placement and LD scrub) and its infra-test routing |
| `test_tree_sitter_freshness.sh` | Tests `scripts/tree-sitter-freshness.sh`: its inputs, check and ensure verdicts and test-only overrides |
| `test_tree_sitter_generate_stamp.sh` | Tests `scripts/tree-sitter-generate.sh`: its stamps, regeneration, failure handling and untracked outputs |
| `test_tree_sitter_build_rs.sh` | Tests `tree-sitter-reify/build.rs` on a fixture crate: generation into `$OUT_DIR`, rerun triggers, the repair of a stale archive |
| `verify_events.py` | Stdlib reader and CLI for the `REIFY_VERIFY_EVENT_LOG` verify event channel |
| `test_verify_events.sh` | Tests the verify event channel: its writers, member isolation and `verify_events.py` |
| `test_verify_events.py` | Its stdlib-unittest body |
