import { fileURLToPath } from 'node:url';
import { defineConfig, type TestProjectInlineConfiguration } from 'vitest/config';
import solidPlugin from 'vite-plugin-solid';
import {
  FRESH_MODULES_PROJECT,
  listSharedModuleTestFiles,
  NON_GUI_TEST_DIRECTORIES,
  SHARED_MODULES_PROJECT,
} from './vitest-project-partition';
import { verifyLanePool } from './vitest-verify-lane';

// Fork cap and teardownTimeout under verify (FM2, task 4856): see vitest-verify-lane.ts.
const verifyLane = verifyLanePool(process.env.DF_VERIFY_ROLE);

// Test files that may share a reused fork worker's module graph; every other
// test file gets a fresh module graph (task 7642, see
// docs/notes/gui-vitest-shared-workers.md).
const SHARED_MODULE_TEST_FILES = listSharedModuleTestFiles(
  fileURLToPath(new URL('.', import.meta.url)),
);

const sharedModulesProject: TestProjectInlineConfiguration = {
  extends: true,
  test: {
    name: SHARED_MODULES_PROJECT,
    include: SHARED_MODULE_TEST_FILES,
    poolOptions: { forks: { isolate: false } },
  },
};

const freshModulesProject: TestProjectInlineConfiguration = {
  extends: true,
  test: {
    name: FRESH_MODULES_PROJECT,
    exclude: SHARED_MODULE_TEST_FILES,
    poolOptions: { forks: { isolate: true } },
  },
};

export default defineConfig({
  plugins: [solidPlugin()],
  test: {
    // Raised from vitest defaults (5 000 ms / 10 000 ms) to absorb the
    // cargo-concurrency scheduling jitter that starves the Node event loop
    // when cross-worktree cargo workers saturate the 32-token jobserver
    // (esc-2915-17 / esc-3061-3, task 3185). These values replace the
    // per-test overrides that were previously scattered across test files.
    // hookTimeout raised from 30 000 to 90 000 to cover the viewport/index
    // cold-import (~2.3 s normally, but can balloon to >30 s under heavy
    // cross-worktree cargo load; esc-3061-3 class of jitter).
    testTimeout: 15_000,
    hookTimeout: 90_000,
    // ADDITIONAL to 'default', so human-readable output is unchanged. Registered
    // unconditionally rather than only under verify (vitest-verify-lane.ts): it
    // is inert unless the worker->host RPC starvation signature matches, and a
    // local reproduction should classify identically (task 7630). The
    // test-counts reporter is inert unless verify names REIFY_VITEST_TEST_COUNTS
    // (task 11975), and the confirm-failed reporter unless verify names
    // REIFY_VITEST_CONFIRM_EVENTS (task 12227).
    reporters: [
      'default',
      './vitest-worker-rpc-flake-reporter.ts',
      './vitest-test-counts-reporter.ts',
      './vitest-confirm-failed-reporter.ts',
    ],
    // Raised under verify: see vitest-verify-lane.ts.
    teardownTimeout: verifyLane.teardownTimeout,
    environment: 'jsdom',
    globals: true,
    // Global jsdom Range rectangle-measurement polyfills (task #5361 /
    // esc-5361-2). jsdom's Range lacks getClientRects/getBoundingClientRect;
    // CodeMirror's drawSelection() (newly activated by the PRIMARY-selection
    // guard) measures selection rects via a Range and routes the resulting
    // throw to console.error, tripping ide-affordances.e2e.test.ts's
    // zero-console-error gate. The setup file installs standards-shaped stubs
    // only when absent. Must be a global setupFile: per-test jsdom isolation
    // means an in-test polyfill can't reach other test files.
    setupFiles: ['./vitest.setup.ts'],
    // Fails the run if the projects below do not run each gui test file in
    // exactly the project vitest-project-partition.ts assigns it (task 7642).
    // Only the root project's copy checks; the projects inherit it as a no-op.
    globalSetup: ['./vitest-partition-guard.ts'],
    // @solidjs/testing-library registers afterEach(cleanup) when it is
    // evaluated, which a shared-modules worker does only once. vitest.setup.ts
    // registers cleanup for every file instead; switching the import-time hook
    // off leaves that as the only registration (task 7642).
    env: { STL_SKIP_AUTO_CLEANUP: 'true' },
    exclude: NON_GUI_TEST_DIRECTORIES.map((directory) => `${directory}/**`),
    transformMode: {
      web: [/\.[jt]sx?$/],
    },
    server: {
      deps: {
        // vite-plugin-solid externals solid-js so Node resolves it.
        // Add 'development' + 'browser' conditions so Node picks dist/dev.js
        // (where createEffect works) instead of dist/server.js (no-op).
        conditions: ['development', 'browser'],
      },
    },
    // Fork workers are reused across test files (isolate: false); whether a
    // file also gets a fresh module graph is decided per project below (task
    // 7642, see docs/notes/gui-vitest-shared-workers.md). The worker cap under
    // verify comes from vitest-verify-lane.ts.
    poolOptions: {
      forks: { isolate: false, ...verifyLane.forks },
    },
    projects:
      SHARED_MODULE_TEST_FILES.length === 0
        ? [freshModulesProject]
        : [sharedModulesProject, freshModulesProject],
  },
  resolve: {
    conditions: ['development', 'browser'],
  },
});
