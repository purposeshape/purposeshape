import { describe, expect, it, vi } from 'vitest'
import { restoreGlobalBaseline } from '../../vitest-shared-worker'

describe('restoreGlobalBaseline', () => {
  it('removes a global stubbed with vi.stubGlobal', () => {
    vi.stubGlobal('__vitestSharedWorkerProbe', 42)

    restoreGlobalBaseline()

    expect('__vitestSharedWorkerProbe' in globalThis).toBe(false)
  })

  it('removes an env var stubbed with vi.stubEnv', () => {
    vi.stubEnv('VITEST_SHARED_WORKER_PROBE', 'x')

    restoreGlobalBaseline()

    expect(process.env.VITEST_SHARED_WORKER_PROBE).toBeUndefined()
  })

  it('switches fake timers back to real ones', () => {
    vi.useFakeTimers()

    restoreGlobalBaseline()

    expect(vi.isFakeTimers()).toBe(false)
  })

  it('puts back a method replaced with vi.spyOn', () => {
    const original = () => 'original'
    const shared = { method: original }
    vi.spyOn(shared, 'method').mockReturnValue('spied')

    restoreGlobalBaseline()

    expect(shared.method).toBe(original)
  })

  it('puts a configured vi.fn back to its original implementation with no recorded calls', () => {
    const shared = vi.fn(() => 'created')
    shared.mockReturnValue('configured')
    shared()

    restoreGlobalBaseline()

    expect(shared).not.toHaveBeenCalled()
    expect(shared()).toBe('created')
  })
})
