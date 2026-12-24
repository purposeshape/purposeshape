import { describe, expect, it } from 'vitest'
import { verifyLanePool } from '../../vitest-verify-lane'

describe('verifyLanePool', () => {
  it.each([
    ['unset', undefined],
    ['empty', ''],
  ])('leaves the fork pool uncapped when the role is %s', (_label, role) => {
    const pool = verifyLanePool(role)
    expect(pool.forks).not.toHaveProperty('maxForks')
    expect(pool.teardownTimeout).toBe(10_000)
  })

  it.each(['task', 'merge'])('caps the fork pool for the %s role', (role) => {
    const pool = verifyLanePool(role)
    expect(pool.forks.maxForks).toBe(4)
    expect(pool.teardownTimeout).toBe(120_000)
  })
})
