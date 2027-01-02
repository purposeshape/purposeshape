import { defineConfig } from 'vitest/config';
import { STARVATION_TIMEOUTS, verifyLanePool } from '../vitest-verify-lane';

export default defineConfig({
  test: {
    ...STARVATION_TIMEOUTS,
    ...verifyLanePool(process.env.DF_VERIFY_ROLE),
    // The counts reporter is inert unless verify names REIFY_VITEST_TEST_COUNTS.
    reporters: ['default', '../vitest-test-counts-reporter.ts'],
    environment: 'node',
    globals: true,
    include: ['src/**/*.test.ts', 'src/__tests__/**/*.test.ts'],
  },
});
