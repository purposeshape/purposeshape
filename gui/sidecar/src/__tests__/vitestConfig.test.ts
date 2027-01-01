import { execFile } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { resolveConfig } from 'vitest/node';

// What gui/sidecar/vitest.config.ts gives a verify run. Checked on the config vitest resolves and
// on a real run of it, so a setting vitest does not take counts as missing.

const SIDECAR_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const VITEST = path.join(SIDECAR_ROOT, 'node_modules', '.bin', 'vitest');
const ONE_TEST_FILE = 'src/__tests__/utils.test.ts';
/** About three times the slowest child seen on a starved host (45 s, the suite at a 0.2 CPU quota). */
const CHILD_TIMEOUT_MS = 120_000;

const execFileAsync = promisify(execFile);

/** One line of the file verify names in REIFY_VITEST_TEST_COUNTS; schema: gui/vitest-test-counts-reporter.ts. */
interface CountsLine {
  v: number;
  modules: Array<{ module: string; collected: boolean; selected: number; reported: number }>;
}

async function resolvedSettings(verifyRole: string) {
  vi.stubEnv('DF_VERIFY_ROLE', verifyRole);
  const { vitestConfig } = await resolveConfig({ root: SIDECAR_ROOT });
  return {
    testTimeout: vitestConfig.testTimeout,
    hookTimeout: vitestConfig.hookTimeout,
    teardownTimeout: vitestConfig.teardownTimeout,
    maxWorkers: vitestConfig.maxWorkers,
  };
}

describe('gui/sidecar/vitest.config.ts', () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it.each([
    { role: '', teardownTimeout: 10_000, maxWorkers: undefined },
    { role: 'merge', teardownTimeout: 120_000, maxWorkers: 4 },
    { role: 'offline', teardownTimeout: 120_000, maxWorkers: 4 },
  ])('allows for a CPU-starved host when the verify role is $role', async ({ role, teardownTimeout, maxWorkers }) => {
    expect(await resolvedSettings(role)).toEqual({
      testTimeout: 15_000,
      hookTimeout: 90_000,
      teardownTimeout,
      maxWorkers,
    });
  });

  it('appends its test counts to the file verify names', async () => {
    const scratchDir = fs.mkdtempSync(path.join(os.tmpdir(), 'reify-sidecar-counts-'));
    const countsPath = path.join(scratchDir, 'counts.jsonl');
    try {
      // Asynchronous: a synchronous child would block this worker's event loop until it exits, so
      // the test's own timeout could not fire and the worker would report nothing meanwhile.
      await execFileAsync(VITEST, ['run', ONE_TEST_FILE], {
        cwd: SIDECAR_ROOT,
        env: { ...process.env, REIFY_VITEST_TEST_COUNTS: countsPath },
        timeout: CHILD_TIMEOUT_MS,
        killSignal: 'SIGKILL',
      });

      const lines = fs.readFileSync(countsPath, 'utf8').trimEnd().split('\n');
      expect(lines).toHaveLength(1);
      const { v, modules } = JSON.parse(lines[0]) as CountsLine;
      expect(v).toBe(1);
      expect(modules).toHaveLength(1);
      const [counts] = modules;
      expect(counts.module.endsWith(`/${ONE_TEST_FILE}`), counts.module).toBe(true);
      expect(counts.collected).toBe(true);
      expect(counts.selected).toBeGreaterThan(0);
      expect(counts.reported).toBe(counts.selected);
    } finally {
      fs.rmSync(scratchDir, { recursive: true, force: true });
    }
  }, CHILD_TIMEOUT_MS + 5_000);
});
