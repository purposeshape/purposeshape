// The fork-pool settings vitest uses under verify (FM2, esc-4853-42 / task
// 4856): a vitest host starved by its own fork workers misses birpc's 60 s
// worker->host RPC bound, which fails the run. Every verify role shares the
// host, and the offline lane runs at nice 19, so any non-empty DF_VERIFY_ROLE
// gets the cap; an unset or empty role is a local run and keeps full
// parallelism. See docs/notes/verify-pipeline-knobs.md.

/** Concurrent fork workers allowed when vitest runs under verify. */
const VERIFY_LANE_MAX_FORKS = 4
/** Worker teardown budget under verify, raised from vitest's default. */
const VERIFY_LANE_TEARDOWN_TIMEOUT_MS = 120_000
/** vitest's own default worker teardown budget, kept for local runs. */
const LOCAL_TEARDOWN_TIMEOUT_MS = 10_000

export interface VerifyLanePool {
  readonly forks: { readonly maxForks?: number }
  readonly teardownTimeout: number
}

export function isVerifyLane(verifyRole: string | undefined): boolean {
  return Boolean(verifyRole)
}

export function verifyLanePool(verifyRole: string | undefined): VerifyLanePool {
  return isVerifyLane(verifyRole)
    ? { forks: { maxForks: VERIFY_LANE_MAX_FORKS }, teardownTimeout: VERIFY_LANE_TEARDOWN_TIMEOUT_MS }
    : { forks: {}, teardownTimeout: LOCAL_TEARDOWN_TIMEOUT_MS }
}
