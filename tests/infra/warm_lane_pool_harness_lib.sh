#!/usr/bin/env bash
# tests/infra/warm_lane_pool_harness_lib.sh — the harness of the warm-lane pool
# end-to-end gate, tests/infra/test_warm_lane_pool.sh (task 8723). Its own suite
# is tests/infra/test_warm_lane_pool_harness_lib.sh.
#
# Sourcing it defines functions, constants and empty state only: no mktemp, no
# trap.
#
# Provides:
#   REPO_ROOT, PROVISION_SCRIPT  a caller may reassign PROVISION_SCRIPT, which
#                                the detectors run to provision a loopback
#   detect_substrate             0 and _GATE_DIR=<reflink-capable dir>, else 1;
#                                _GATE_DIR_CLEANUP=1 when it provisioned the dir
#   detect_private_substrate     the same for a mount no shared /tmp can dilute:
#                                _B11_GATE_DIR, _B11_GATE_DIR_CLEANUP
#   release_substrates           unmount what the two detectors provisioned
#   _skip <reason>               end the suite green, with SKIP on stderr
#   run_passset <manifest>       a workspace's normalized test pass-set; 3 when
#                                the run produced none to trust
#   _spawn_pinning_reader <lock_file> <ready_marker> <clone_done_marker> <src> <dst> ...
#                                a clone that keeps its source's flock -s until
#                                killed; its PID is in _PINNING_READER_PID
#   and everything test_helpers.sh provides, which it sources.
#
# Designed to be sourced, not executed directly:
#   source "$SCRIPT_DIR/warm_lane_pool_harness_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_WARM_LANE_POOL_HARNESS_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_WARM_LANE_POOL_HARNESS_LIB_SOURCED=1

_POOL_HARNESS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$_POOL_HARNESS_DIR/../.." && pwd)"
PROVISION_SCRIPT="$REPO_ROOT/scripts/provision-warm-lane-fs.sh"

[ -f "$_POOL_HARNESS_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $_POOL_HARNESS_DIR/test_helpers.sh"
    exit 1
}
# shellcheck source=tests/infra/test_helpers.sh
source "$_POOL_HARNESS_DIR/test_helpers.sh"

# ── The reflink substrate: detection, teardown, skip ──────────────────────────

_GATE_DIR=""            # set by detect_substrate to the reflink-capable dir
_GATE_DIR_CLEANUP=0     # 1 = we provisioned the mount; release_substrates unmounts it
_B11_GATE_DIR=""        # set by detect_private_substrate to B11's private dir
_B11_GATE_DIR_CLEANUP=0 # 1 = detect_private_substrate self-provisioned; likewise

# detect_substrate() — Substrate acquisition ladder; sets _GATE_DIR on success.
#   Returns 0 when a reflink-capable directory is found, 1 otherwise.
#   Ladder:
#     1. REIFY_WARM_LANE_MOUNT (env) — probe cp --reflink=always inside it.
#     2. Scratch-dir reflink probe in ${TMPDIR:-/tmp}.
#     3. REIFY_RUN_WARM_LANE_GATE=1 — provision ephemeral loopback via
#        provision-warm-lane-fs.sh; sets _GATE_DIR_CLEANUP=1 for teardown.
detect_substrate() {
    local probe_src probe_dst probe_tmp
    probe_src=""
    probe_dst=""
    probe_tmp=""

    # 1. Caller-supplied mount
    if [ -n "${REIFY_WARM_LANE_MOUNT:-}" ] && [ -d "${REIFY_WARM_LANE_MOUNT}" ]; then
        probe_src="$(mktemp "${REIFY_WARM_LANE_MOUNT}/.reflink-probe-src-XXXXXX" 2>/dev/null)" || true
        if [ -n "$probe_src" ] && [ -f "$probe_src" ]; then
            probe_dst="${probe_src}.dst"
            if cp --reflink=always "$probe_src" "$probe_dst" 2>/dev/null; then
                rm -f "$probe_src" "$probe_dst" 2>/dev/null || true
                _GATE_DIR="${REIFY_WARM_LANE_MOUNT}"
                return 0
            fi
            rm -f "$probe_src" "$probe_dst" 2>/dev/null || true
        fi
        echo "detect_substrate: REIFY_WARM_LANE_MOUNT reflink probe failed" >&2
    fi

    # 2. Scratch-dir reflink probe in TMPDIR (usually /tmp)
    probe_tmp="$(mktemp -d "${TMPDIR:-/tmp}/warm-lane-scratch-XXXXXX" 2>/dev/null)" || true
    if [ -n "$probe_tmp" ] && [ -d "$probe_tmp" ]; then
        probe_src="$probe_tmp/probe.src"
        probe_dst="$probe_tmp/probe.dst"
        : > "$probe_src"
        if cp --reflink=always "$probe_src" "$probe_dst" 2>/dev/null; then
            _GATE_DIR="$(dirname "$probe_tmp")"
            rm -rf "$probe_tmp" 2>/dev/null || true
            return 0
        fi
        rm -rf "$probe_tmp" 2>/dev/null || true
    fi

    # 3. Opt-in ephemeral loopback via provision-warm-lane-fs.sh
    if [ "${REIFY_RUN_WARM_LANE_GATE:-}" = "1" ]; then
        local mount_out
        mount_out="$(bash "$PROVISION_SCRIPT" 2>/dev/null)" || {
            echo "detect_substrate: provision-warm-lane-fs.sh failed" >&2
            return 1
        }
        if [ -n "${mount_out:-}" ] && [ -d "${mount_out}" ]; then
            _GATE_DIR="$mount_out"
            _GATE_DIR_CLEANUP=1
            return 0
        fi
    fi

    return 1
}

# detect_private_substrate() — substrate detector for Block B11 of
#   test_warm_lane_pool.sh; sets _B11_GATE_DIR on success. Mirrors
#   detect_substrate() rung-for-rung, EXCEPT rung 2 (the shared ${TMPDIR:-/tmp}
#   scratch probe) is DELIBERATELY OMITTED: a df --output=avail delta measured
#   on shared /tmp is not immune to an arbitrary concurrent disk-writer (OS
#   process, other host tasks) diluting the free-space reading between the
#   before/after snapshots — that dilution would reintroduce the exact flake
#   this detector exists to remove (task #4928). Only a private, dedicated mount
#   (an explicit REIFY_WARM_LANE_MOUNT override, or a loopback self-provisioned
#   via provision-warm-lane-fs.sh) is acceptable for B11's df-flatness
#   measurement.
#   Returns 0 when a private reflink-capable directory is found, 1 otherwise.
#   Ladder (rung numbers mirror detect_substrate(); rung 2 omitted):
#     1. REIFY_WARM_LANE_MOUNT (env) — probe cp --reflink=always inside it.
#     3. REIFY_RUN_WARM_LANE_GATE=1 — provision ephemeral loopback via
#        provision-warm-lane-fs.sh; sets _B11_GATE_DIR_CLEANUP=1 for teardown.
detect_private_substrate() {
    local probe_src probe_dst
    probe_src=""
    probe_dst=""

    # 1. Caller-supplied mount
    if [ -n "${REIFY_WARM_LANE_MOUNT:-}" ] && [ -d "${REIFY_WARM_LANE_MOUNT}" ]; then
        probe_src="$(mktemp "${REIFY_WARM_LANE_MOUNT}/.reflink-probe-src-XXXXXX" 2>/dev/null)" || true
        if [ -n "$probe_src" ] && [ -f "$probe_src" ]; then
            probe_dst="${probe_src}.dst"
            if cp --reflink=always "$probe_src" "$probe_dst" 2>/dev/null; then
                rm -f "$probe_src" "$probe_dst" 2>/dev/null || true
                _B11_GATE_DIR="${REIFY_WARM_LANE_MOUNT}"
                return 0
            fi
            rm -f "$probe_src" "$probe_dst" 2>/dev/null || true
        fi
        echo "detect_private_substrate: REIFY_WARM_LANE_MOUNT reflink probe failed" >&2
    fi

    # 2. Scratch-dir reflink probe in shared ${TMPDIR:-/tmp} — DELIBERATELY
    #    OMITTED here (see function header). detect_substrate() still runs it
    #    for the other substrate-gated blocks, which measure fresh-unit counts
    #    / coherence and are immune to free-space dilution.

    # 3. Opt-in ephemeral loopback via provision-warm-lane-fs.sh
    if [ "${REIFY_RUN_WARM_LANE_GATE:-}" = "1" ]; then
        local mount_out
        mount_out="$(bash "$PROVISION_SCRIPT" 2>/dev/null)" || {
            echo "detect_private_substrate: provision-warm-lane-fs.sh failed" >&2
            return 1
        }
        if [ -n "${mount_out:-}" ] && [ -d "${mount_out}" ]; then
            _B11_GATE_DIR="$mount_out"
            _B11_GATE_DIR_CLEANUP=1
            return 0
        fi
    fi

    return 1
}

# release_substrates — unmount whatever the two detectors provisioned. The
# caller runs it from its own EXIT trap: this lib installs none, because bash
# EXIT traps do not stack.
release_substrates() {
    if [ "${_GATE_DIR_CLEANUP:-0}" = "1" ] && [ -n "${_GATE_DIR:-}" ]; then
        ${REIFY_WARM_LANE_SUDO:-sudo} umount "${_GATE_DIR}" 2>/dev/null || true
    fi
    # Guarded `!=`: when detect_private_substrate's rung 3 reused the SAME
    # idempotent loopback the main gate already provisioned, _GATE_DIR_CLEANUP
    # above already tears it down — avoid a double-unmount.
    if [ "${_B11_GATE_DIR_CLEANUP:-0}" = "1" ] && [ -n "${_B11_GATE_DIR:-}" ] \
        && [ "${_B11_GATE_DIR}" != "${_GATE_DIR:-}" ]; then
        ${REIFY_WARM_LANE_SUDO:-sudo} umount "${_B11_GATE_DIR}" 2>/dev/null || true
    fi
}

# _skip(reason) — emit SKIP on stderr, call test_summary (counts so far), exit 0.
_skip() {
    echo "SKIP: $*" >&2
    test_summary
    exit 0
}

# ── The test pass-set of a cargo workspace ────────────────────────────────────

# _passset_normalize_nextest — pure stdin→stdout normalizer for `cargo nextest run`
# output.  Selects PASS/FAIL/SKIP lines, strips BOTH volatile columns nextest
# emits per result line — the bracketed duration (e.g. `[   0.012s]`) and the
# `(N/M)` progress counter — collapses internal whitespace, trims, and sorts →
# produces a byte-stable pass-set string suitable for comparison.
#
# The `(N/M)` counter must be stripped too, not just the timing (#5878): it
# encodes nondeterministic test-COMPLETION order (nextest runs test binaries
# in parallel), so leaving it in place makes the trailing `sort` order by
# completion rather than by test identifier — serializing an identical test
# set into two different byte strings depending on which test happened to
# finish first.
#
# nextest RIGHT-ALIGNS the counter's numerator to the width of the run
# total, so `(1/2)`, `( 1/12)`, and `(  1/105)` are all the same token with
# 0/1/2 leading spaces of padding — the strip regex must tolerate that
# padding. Without it, the strip silently no-ops on padded lines while
# still succeeding on unpadded ones in the very same run, yielding a
# partially-normalized, interleaved stream that is harder to diagnose than
# a clean failure (#5878).
#
# Used by run_passset's nextest branch and the PS-NORM always-run regression block.
_passset_normalize_nextest() {
    grep -E '^\s*(PASS|FAIL|SKIP)' \
    | sed -E 's/\[[^]]*\]//g' \
    | sed -E 's/\([[:space:]]*[0-9]+\/[0-9]+\)//' \
    | sed -E 's/[[:space:]]+/ /g' \
    | sed -E 's/^ //;s/ $//' \
    | sort
}

# _passset_normalize_cargo_test — pure stdin→stdout normalizer for `cargo test`
# output.  Selects `test ... ok/FAILED/ignored` lines and sorts → produces a
# stable pass-set string for comparison.  Used by run_passset's cargo-test branch
# and the PS-NORM always-run regression block.
_passset_normalize_cargo_test() {
    grep -E '^test .+ \.\.\. (ok|FAILED|ignored)' \
    | sort
}

# _passset_classify_rc(runner, rc, nresults) — pure classifier: reads cargo's
# raw exit status (plus the count of normalized result lines already parsed
# by the caller) and emits exactly ONE classification token on stdout:
#   ok | test-failures | build-failure | no-tests-run | runner-error
# Always exits 0 and touches no globals — a plain function of its three
# positional args, unit-testable with canned integers (Block PS-RC arm A
# of test_warm_lane_pool_harness_lib.sh).
#
# rc table is EMPIRICALLY PROBED on this host (cargo-nextest 0.9.136), not
# guessed — see Block PS-RC's header for the full probe writeup:
#   nextest:    0→ok (or no-tests-run if nresults==0); 4→no-tests-run;
#               100→test-failures, UNLESS nresults==0: rc=100 with ZERO
#               parsed result lines means _passset_normalize_nextest parsed
#               nothing (output-format drift, the #5878 failure shape) —
#               not an honest test failure — so that combination is
#               runner-error instead; 101→build-failure; else→runner-error.
#   cargo-test: libtest returns rc=101 for BOTH a compile failure and an
#               honest test failure — the exit code alone cannot
#               distinguish them, so nresults is the disambiguator: rc==0 is
#               ok (or no-tests-run if nresults==0); rc==101 is test-failures
#               when nresults>0, else build-failure. Any OTHER nonzero rc
#               (127 command-not-found, 130/137 signal death, a bad
#               manifest/argument, …) is runner-error, NOT build-failure —
#               101 is the only code libtest overloads for a compile
#               failure, so mislabeling an unrelated nonzero rc as
#               build-failure would misdirect the reader exactly the way
#               the #5885 defect did.
#   unknown runner → runner-error, so a typo in the caller can never
#               silently read as "ok".
#
# Honest limitation: a multi-crate `cargo test` where one crate fails to
# compile AFTER another crate already emitted its results would classify as
# test-failures rather than build-failure (nresults>0 masks the later
# compile error). Not fixed here — cargo stops at the first compile error in
# practice, so this shape is not reachable today.
_passset_classify_rc() {
    local runner="$1" rc="$2" nresults="$3"
    case "$runner" in
        nextest)
            case "$rc" in
                0)   if [ "$nresults" -eq 0 ]; then echo "no-tests-run"; else echo "ok"; fi ;;
                4)   echo "no-tests-run" ;;
                100) if [ "$nresults" -eq 0 ]; then echo "runner-error"; else echo "test-failures"; fi ;;
                101) echo "build-failure" ;;
                *)   echo "runner-error" ;;
            esac
            ;;
        cargo-test)
            if [ "$rc" -eq 0 ]; then
                if [ "$nresults" -eq 0 ]; then echo "no-tests-run"; else echo "ok"; fi
            elif [ "$rc" -eq 101 ]; then
                if [ "$nresults" -gt 0 ]; then echo "test-failures"; else echo "build-failure"; fi
            else
                echo "runner-error"
            fi
            ;;
        *)
            echo "runner-error"
            ;;
    esac
    return 0
}

# _passset_report_failure(class, manifest, rc, runner) — loud, greppable
# diagnostic for a run_passset() classification other than ok/test-failures.
# Writes a multi-line block to STDERR ONLY (grouped `{ …; } >&2`) and never
# touches stdout, so a fatal run's diagnostic can never corrupt the pass-set
# string the caller captures via `$( )` — that byte-stability is what keeps
# the comparison in test_warm_lane_pool.sh's Block PS unchanged (#5885). Always
# returns 0; all four fields are interpolated from the arguments, never hardcoded.
#
# Line 1 carries the single stable marker token PASSSET-RUN-FAILURE plus
# machine-readable class=/runner=/rc=/manifest= fields (grep-friendly).
# The remaining lines exist to stop the #5878-shaped misdiagnosis by name:
# a reader who sees Block PS's identity assert fail must land here and learn
# this is a BUILD/RUNNER failure, NOT a warm-lane CoW divergence.
_passset_report_failure() {
    local class="$1" manifest="$2" rc="$3" runner="$4"
    {
        echo "ERROR: PASSSET-RUN-FAILURE class=$class runner=$runner rc=$rc manifest=$manifest"
        echo "  run_passset() could not produce a valid pass-set: the cargo run"
        echo "  did not complete (see class= above)."
        echo "  This is a BUILD/RUNNER failure, NOT a warm-lane CoW divergence (#5885)."
    } >&2
    return 0
}

# _passset_finish(runner, rc, nresults, manifest) — shared tail of BOTH
# run_passset() branches (amendment, #5885): classify the run via
# _passset_classify_rc and, for any class other than ok/test-failures, emit
# the loud diagnostic via _passset_report_failure. Returns 0 for ok/
# test-failures (an honest pass or an honest test failure — the caller's
# already-printed pass-set is the right thing to compare) and 3 otherwise.
# Before this helper existed the nextest and cargo-test branches carried a
# byte-for-byte copy of this classify→report→return dispatch; extracting it
# keeps the two branches from drifting out of sync by hand.
#
# Caller contract: the pass-set MUST already be printf'd to stdout BEFORE
# calling this — _passset_finish itself writes nothing to stdout (only
# _passset_report_failure's stderr diagnostic, and only on the fatal path),
# so that ordering is what keeps a caller's captured `$( )` pass-set string
# byte-stable even when the run turns out to be unusable.
_passset_finish() {
    local runner="$1" rc="$2" nresults="$3" manifest="$4"
    local class
    class="$(_passset_classify_rc "$runner" "$rc" "$nresults")"
    case "$class" in
        ok|test-failures) return 0 ;;
        *)
            _passset_report_failure "$class" "$manifest" "$rc" "$runner"
            return 3
            ;;
    esac
}

# run_passset(manifest) — run the workspace tests (cargo nextest run if available,
# else cargo test) and produce a normalized, deterministic string capturing the
# sorted test identifiers plus the pass/fail counts.  Output is on stdout.
# Env: CARGO_INCREMENTAL=0, RUSTC_WRAPPER="", RUSTFLAGS="" (matches build env).
#
# Normalization:
#   - nextest branch: PASS/FAIL/SKIP lines → _passset_normalize_nextest (strips
#     the volatile `[...]` timing column AND the `(N/M)` progress counter →
#     byte-stable across independent builds and parallel-run completion order).
#   - cargo test branch: `test ... ok/FAILED/ignored` lines (already timing-free
#     and counter-free) → grep + sort only (nothing volatile to strip).
# The output format is designed to be byte-comparable between two runs on
# semantically identical workspaces.
#
# rc contract (#5885): cargo's exit status is classified via
# _passset_classify_rc (dispatched through the shared _passset_finish tail —
# see its docblock above) and is NOT swallowed. Returns 0 for the ok/
# test-failures classes (an honest pass or an honest test failure — the
# caller's pass-set comparison is the right way to observe those). Returns 3
# for build-failure/no-tests-run/runner-error — a run that did NOT produce a
# trustworthy pass-set. In both cases the pass-set string is printed to
# STDOUT FIRST, so a caller capturing via `$( )` sees the exact same bytes
# it always has; the fatal-path diagnostic (_passset_report_failure) goes to
# STDERR ONLY and never touches stdout, so it cannot corrupt that captured
# string. See Block PS-RC (arms C/D) for the wiring coverage and Block PS
# for the consumer.
run_passset() {
    local manifest="$1"
    local test_output passed=0 failed=0 ignored=0
    local rc=0 nresults=0

    if command -v cargo-nextest >/dev/null 2>&1 || \
       cargo nextest --version >/dev/null 2>&1; then
        # Capture raw output + rc FIRST, normalize SECOND — keeps
        # _passset_normalize_nextest a pure stdin→stdout filter and makes rc
        # a plain local, avoiding PIPESTATUS (which cannot escape the `$( )`
        # that captures the pass-set). `raw` is declared bare on its own
        # line: `local raw="$(cmd)" || rc=$?` would capture `local`'s exit
        # status instead of cargo's, silently reintroducing the swallow.
        local raw
        raw="$(
            CARGO_INCREMENTAL=0 RUSTC_WRAPPER="" RUSTFLAGS="" \
                cargo nextest run \
                    --manifest-path "$manifest" \
                    --no-fail-fast 2>&1
        )" || rc=$?
        test_output="$(printf '%s\n' "$raw" | _passset_normalize_nextest || true)"
        # Count outcomes from the NORMALIZED (timing-free) lines
        passed="$(printf '%s\n' "$test_output" | grep -c '^PASS' || true)"
        failed="$(printf '%s\n' "$test_output" | grep -c '^FAIL' || true)"
        nresults="$(printf '%s\n' "$test_output" | grep -c '.' || true)"
        printf 'passed=%s failed=%s\n%s\n' "$passed" "$failed" "$test_output"
        _passset_finish nextest "$rc" "$nresults" "$manifest" || return 3
    else
        # cargo test: capture raw output + rc FIRST, normalize SECOND — same
        # split as the nextest branch above, same rationale (avoids
        # PIPESTATUS; keeps the normalizer a pure filter; `raw` declared
        # bare so its assignment's own exit status, not `local`'s, reaches
        # `|| rc=$?`).
        #
        # NOTE: no `-- --test-output immediate-fail` here. That flag is
        # NEXTEST-only; libtest rejects it (`error: Unrecognized option:
        # 'test-output'`, probed empirically) and aborts before running any
        # test, so restoring it would make this branch report
        # build-failure on EVERY run, healthy or not (#5885) — do not add
        # it back.
        local raw
        raw="$(
            CARGO_INCREMENTAL=0 RUSTC_WRAPPER="" RUSTFLAGS="" \
                cargo test \
                    --manifest-path "$manifest" 2>&1
        )" || rc=$?
        # Extract sorted test identifiers via _passset_normalize_cargo_test
        local test_lines
        test_lines="$(printf '%s\n' "$raw" \
            | _passset_normalize_cargo_test \
            || true)"
        passed="$(printf '%s\n' "$test_lines" | grep -c '\.\.\. ok$' || true)"
        failed="$(printf '%s\n' "$test_lines" | grep -c '\.\.\. FAILED$' || true)"
        ignored="$(printf '%s\n' "$test_lines" | grep -c '\.\.\. ignored$' || true)"
        # _passset_normalize_cargo_test's regex matches ONLY ok/FAILED/ignored
        # lines (no other category passes through), so the total result-line
        # count is exactly their sum — no need for a 4th grep pass over
        # $test_lines to recompute what these three greps already counted.
        nresults=$(( passed + failed + ignored ))
        printf 'passed=%s failed=%s ignored=%s\n%s\n' \
            "$passed" "$failed" "$ignored" "$test_lines"
        # libtest exits 101 for BOTH a compile failure and an honest test
        # failure — nresults (not rc alone) is what tells them apart.
        _passset_finish cargo-test "$rc" "$nresults" "$manifest" || return 3
    fi
}

# ── The pinning reader ────────────────────────────────────────────────────────

# _spawn_pinning_reader <lock_file> <ready_marker> <clone_done_marker> <src> <dst> [hold_s] [reflink_mode]
# Backgrounds a reader that: takes flock -s on <lock_file>, signals
# <ready_marker>, runs `cp -a --reflink=<reflink_mode> <src> <dst>`, signals
# <clone_done_marker> — then DELIBERATELY keeps holding flock -s
# (`exec sleep hold_s`, default 3600) until the caller kills it.
#
# hold_s defaults to a large-but-bounded 3600s: a belt-and-braces anti-hang
# ceiling, not a timing dependency. The operation under test while the lock
# must stay held (a real cargo build + refresh-warm-base.sh flip, in B11's
# case) has no bound of its own, so a short fixed window (the previous default
# of 120) can itself become a source of intermittent flakes on a loaded host —
# teardown is solely the caller's kill+wait.
# The subshell's final statement is `exec sleep`, not a bare `sleep`, so
# the PID returned to the caller is GUARANTEED — independent of bash's
# undocumented last-command fork-suppression optimization — to be the
# fd-205 holder: do not append a further command after it, or `kill` would
# reap an orphaned sleep that keeps flock -s (and thus the lock) held for
# the rest of the window.
#
# Invariant that Block BH of test_warm_lane_pool_harness_lib.sh (BH3/BH4) and
# Block B11 of test_warm_lane_pool.sh rely on: once a marker is visible, the
# returned PID is the ONLY process carrying fd 205. Every child the subshell
# forks inherits fd 205, a dup of the flocked open file description, and the
# lock lives until the LAST holder of that description exits. A marker is
# visible before its writer exits, so each child except flock(1) (reaped
# before the ready marker can exist) closes 205 (`205>&-`); a kill landing
# mid-write then still releases the lock. Same fix as task 11322's
# _start_lock_holder in test_seed_lane_lock_release_soak.sh.
#
# The subshell's stdout/stderr are redirected to
# /dev/null so a reader stranded by a caller bug (teardown skipped) cannot
# hold a capturing pipe (e.g. run_all.sh) open for up to hold_s.
#
# reflink_mode defaults to "auto": this helper is shared between the
# always-run Block BH (plain /tmp, no reflink support required or expected)
# and the substrate-gated B11 fixture (a confirmed reflink-capable mount).
# =auto opportunistically takes the CoW path whenever the underlying FS
# supports it and falls back to a normal copy elsewhere instead of
# hard-failing, which is what makes Block BH genuinely FS-agnostic. B11
# passes "always" explicitly so that a substrate which turns out not to be
# reflink-capable fails loud, rather than silently degrading to a full byte
# copy that would still pass every remaining B11 assertion.
#
# The shared lock models the D8 dir-entry refcount ("this gen must stay
# live"): its lifetime is the CONSUMER's, not the copy's. Signalling
# copy-completion via a separate marker (rather than releasing the lock
# there) is what lets a caller wait for "clone finished" and "lock
# released" as two independent, causally-ordered events instead of
# conflating them — the conflation was the pre-#5866 B11 bug.
#
# The caller is responsible for teardown: `kill "$_PINNING_READER_PID"
# 2>/dev/null || true; wait "$_PINNING_READER_PID" 2>/dev/null || true`.
#
# Sets in the caller's scope: _PINNING_READER_PID — the background PID.
# (A `pid=$(...)` capture is impossible here: command substitution would
# run the reader in a subshell that exits immediately, dropping the flock.)
#
# Task: #5866
_spawn_pinning_reader() {
    local lock_file="$1"
    local ready_marker="$2"
    local clone_done_marker="$3"
    local src="$4"
    local dst="$5"
    local hold_s="${6:-3600}"
    local reflink_mode="${7:-auto}"
    touch "$lock_file" 2>/dev/null || true
    (
        flock -s 205
        touch "$ready_marker" 205>&-
        cp -a --reflink="$reflink_mode" "$src" "$dst" 205>&-
        touch "$clone_done_marker" 205>&-
        exec sleep "$hold_s"
    ) 205>"$lock_file" >/dev/null 2>&1 &
    _PINNING_READER_PID=$!
}
