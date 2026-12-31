import { defineConfig } from 'vitest/config';
import { STARVATION_TIMEOUTS, verifyLanePool } from '../vitest-verify-lane';

const verifyLane = verifyLanePool(process.env.DF_VERIFY_ROLE);

export default defineConfig({
  test: {
    ...STARVATION_TIMEOUTS,
    teardownTimeout: verifyLane.teardownTimeout,
    poolOptions: { forks: { ...verifyLane.forks } },
    // The counts reporter is inert unless verify names REIFY_VITEST_TEST_COUNTS.
    reporters: ['default', '../vitest-test-counts-reporter.ts'],
    environment: 'node',
    globals: true,
    include: ['src/**/*.test.ts', 'src/__tests__/**/*.test.ts'],
  },
});
