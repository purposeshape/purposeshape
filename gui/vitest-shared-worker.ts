import { vi } from 'vitest'

// Undoes what a test file leaves behind through vitest's own APIs, so that the
// next file in a reused worker starts from the baseline a fresh fork gives it
// (task 7642). See docs/notes/gui-vitest-shared-workers.md.

export function restoreGlobalBaseline(): void {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
  // vitest 4's restoreAllMocks covers vi.spyOn spies only; resetAllMocks covers vi.fn.
  vi.restoreAllMocks()
  vi.resetAllMocks()
}
