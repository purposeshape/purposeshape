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

  it.each(['task', 'merge', 'offline', 'background'])(
    'caps the fork pool for the %s role',
    (role) => {
      const pool = verifyLanePool(role)
      expect(pool.forks.maxForks).toBe(4)
      expect(pool.teardownTimeout).toBe(120_000)
    },
  )

  // The cap must not hang on a copy of verify's role list: such a copy missed
  // the offline role, whose gui step then ran vitest with nCPU-1 forks.
  it('caps the fork pool for a role this module has never heard of', () => {
    const pool = verifyLanePool('a-role-added-later')
    expect(pool.forks.maxForks).toBe(4)
    expect(pool.teardownTimeout).toBe(120_000)
  })
})
