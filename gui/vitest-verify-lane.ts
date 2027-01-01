// The CPU-starvation allowances of the two vitest suites verify runs, applied
// by gui/vitest.config.ts and gui/sidecar/vitest.config.ts: the per-test and
// per-hook budgets of every run, and the worker pool of a verify run.

/**
 * Raised from vitest's defaults (5 000 ms / 10 000 ms) for every run, because
 * cargo workers in other worktrees can starve the Node event loop (task 3185).
 * hookTimeout also covers the gui viewport's cold import: about 2.3 s on an
 * idle host, over 30 s on a loaded one (esc-3061-3).
 */
export const STARVATION_TIMEOUTS = { testTimeout: 15_000, hookTimeout: 90_000 } as const

// The worker pool (FM2, esc-4853-42 / task 4856): uncapped, vitest starts
// nCPU-1 workers, which on a loaded host starve each other and the vitest host
// process. Every verify role shares the host, and the offline lane runs at nice
// 19, so any non-empty DF_VERIFY_ROLE gets the cap; an unset or empty role is a
// local run and keeps full parallelism. Measurements:
// docs/notes/verify-pipeline-knobs.md.

/** Concurrent workers allowed when vitest runs under verify. */
const VERIFY_LANE_MAX_WORKERS = 4
/**
 * How long a run under verify may spend stopping a worker before vitest logs
 * "Timeout terminating", and closing down before vitest calls process.exit. It
 * kills no worker.
 */
const VERIFY_LANE_TEARDOWN_TIMEOUT_MS = 120_000
/** vitest's own default, kept for local runs. */
const LOCAL_TEARDOWN_TIMEOUT_MS = 10_000

/** A fragment of vitest's `test` config, for a config to spread. */
export interface VerifyLanePool {
  readonly maxWorkers?: number
  readonly teardownTimeout: number
}

function isVerifyLane(verifyRole: string | undefined): boolean {
  return Boolean(verifyRole)
}

export function verifyLanePool(verifyRole: string | undefined): VerifyLanePool {
  return isVerifyLane(verifyRole)
    ? { maxWorkers: VERIFY_LANE_MAX_WORKERS, teardownTimeout: VERIFY_LANE_TEARDOWN_TIMEOUT_MS }
    : { teardownTimeout: LOCAL_TEARDOWN_TIMEOUT_MS }
}
