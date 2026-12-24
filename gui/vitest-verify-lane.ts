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
  return verifyRole === 'task' || verifyRole === 'merge'
}

export function verifyLanePool(verifyRole: string | undefined): VerifyLanePool {
  return isVerifyLane(verifyRole)
    ? { forks: { maxForks: VERIFY_LANE_MAX_FORKS }, teardownTimeout: VERIFY_LANE_TEARDOWN_TIMEOUT_MS }
    : { forks: {}, teardownTimeout: LOCAL_TEARDOWN_TIMEOUT_MS }
}
