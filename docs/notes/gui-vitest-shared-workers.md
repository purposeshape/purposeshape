# GUI vitest: shared fork workers (task 7642)

The gui suite (`gui/vitest.config.ts`) reuses a handful of fork workers across
test files instead of spawning one cold fork per file. This note covers the
mechanism, why a per-file hook is needed, and the rules for gui test authors.
Measured against vitest **3.2.4**; a vitest major upgrade (v4 reworks pools and
`isolate`) must revisit all of it.

## Mechanism

- **Root `poolOptions.forks.isolate: false`.** Workers are reused. vitest's
  forks pool then groups files by project and environment, and recycles the
  workers between groups (its non-isolated branch:
  `groupBy(… project.name + environment.name …)`, then
  `pool.recycleWorkers()`). A worker therefore never serves two projects.
- **Two projects decide whether a file also shares the worker's module graph.**
  - `shared-modules` (project `isolate: false`): an explicit `include` list of
    test files with no module-registry `vi` call. They share cached modules.
  - `fresh-modules` (project `isolate: true`): every other test file. vitest
    resets the mocker and the module cache before each file, inside the reused
    worker (`runBaseTests`: `executor.mocker.reset();
    resetModules(moduleCache, true)`).
- **The routing rule is `MODULE_REGISTRY_CALL` in
  `gui/vitest-project-partition.ts`**: a file goes to `shared-modules` only if
  its own source matches none of the `vi` APIs listed there. The fail-safe
  direction is `fresh-modules`: a comment that merely mentions such a call
  costs speed, never correctness. The same module also says which files are
  gui test files: `*.test.ts(x)` outside the root's `sidecar/` and
  `node_modules/` (`NON_GUI_TEST_DIRECTORIES`, which the root `exclude` is
  built from).
- **`gui/vitest-partition-guard.ts` enforces the partition on every run.** It
  is a `globalSetup`, so it runs in the main process before any worker starts.
  It asks each project for its files (`TestProject.globTestFiles()`) and fails
  the run unless every gui test file runs in exactly the project the partition
  assigns it, and no other file runs at all. That catches a vitest change in
  how a project's `include` / `exclude` merge with the root config under
  `extends: true`, which would otherwise drop files from both projects or put
  a `vi.mock` file in `shared-modules`. vitest always sets up the root project,
  so only the root project's copy checks (`isRootProject()`); the two projects
  inherit the hook and skip it. A run narrowed with `--project` or `--dir`
  does not glob the whole partition and skips the check; positional file
  filters do not narrow it. On failure vitest first prints `No test files
  found`, because no file ran, and then the guard's error listing each file.
- **Even with `isolate: false`, jsdom is fresh per file.** The pool still calls
  `runFiles([file])` per file, and each call builds a new environment.

## Why the per-file hook exists

A reused worker keeps externalized libraries cached, and three of them capture
the FIRST file's `document` at import time:

1. `@testing-library/dom` builds its exported `screen` from `document.body`
   when that module is evaluated.
2. `@solidjs/testing-library` registers `afterEach(cleanup)` when its entry
   module is evaluated, so only the first file in a worker would get it.
   `gui/vitest.config.ts` sets `STL_SKIP_AUTO_CLEANUP` in `test.env` to turn
   that hook off, which leaves the setup body's registration as the only one.
3. Every compiled component calls `solid-js/web`'s
   `delegateEvents(eventNames, document = window.document)` at module
   evaluation, which binds that file's document. Clicks in later files would
   never reach their handlers.

`gui/vitest.setup.ts` undoes these in its **body**, because vitest re-runs a
setup file once per test file but keeps the setup file's imports cached
(`VitestTestRunner.importFile`: `if (source === "setup")
moduleCache.delete(filepath)`, which drops only the setup file itself). It
calls `rebindDomCapturesTo(document)` (re-point `screen`, delegate every one
of solid's `DelegatedEvents` on this document), registers
`afterEach(cleanup)`, and registers `afterAll(restoreGlobalBaseline)` (real
timers, `vi.unstubAllGlobals()`, `vi.unstubAllEnvs()`,
`vi.restoreAllMocks()`). Both functions live in `gui/vitest-shared-worker.ts`
and have no module-scope side effects. `restoreGlobalBaseline` runs in
`afterAll`, not at the next file's start: unstubbing then would write the
previous jsdom's values over the new environment.

## Rules for gui test authors

- **Write module-registry `vi` calls in the test file itself.** That is what
  routes the file to `fresh-modules`. A helper module that calls `vi.mock` is
  invisible to the classifier.
- **Import the module under test statically at top level, never with
  `await import()` in a test body**; vitest hoists `vi.mock` above it. An
  in-body import charges the cold worker→host fetch, queued behind every other
  worker's collection under load, to the first test's `testTimeout`
  (`gui/vitest.config.ts`); on a timeout the body resumes after cleanup and
  renders into the next test's DOM
  (task 12228). Import in a body only after `vi.doMock` / `vi.resetModules`,
  and use those only when a test must not inherit the subject's module-level
  state: with `vi.resetModules` in `beforeEach`, every test pays the fetch. A
  subject whose state lives in the objects it returns needs neither
  (`feaDiagnosticOverlay.overlay.test.ts`, task 12234). To reproduce, merge
  `vitest.config.ts` with a scratch `enforce: 'pre'` plugin whose `transform`
  awaits a timer longer than `testTimeout` for the subject.
- **Never resolve a test from inside a Solid root's async callback**, as in
  `await new Promise((done) => createRoot(async (dispose) => { …expect…; done(); }))`.
  `createRoot` does not await its callback, so a failing `expect` there is an
  unhandled rejection, `done()` is never reached, and vitest reports a
  `testTimeout` timeout instead of the assertion, which the flake ledger cannot
  tell from a host-load flake (task 12561). Either `await createRoot(async
  (dispose) => { … })`, or mount the subject in a synchronous `createRoot` that
  registers `onTestFinished(dispose)` and returns its handles, then await and
  assert in the test body (`mountActivation` in
  `useDefPreviewActivation.test.ts`).
- **Keep host IO out of test bodies.** Read on-disk fixtures, such as
  `gui/src-tauri` sources via `gui/src/__tests__/tauriSource.ts`, at
  collection (module scope or a `describe` body), never in a test or hook
  body; the offline lane runs gui vitest at
  idle IO class (`ionice -c3`), where a synchronous read in a body can outlast
  `testTimeout`. Likewise stub a jsdom not-implemented API the subject probes
  (`vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)`,
  jsdom's own return value) rather than letting jsdom report it: the first
  report formats a source-mapped stack, which reads each frame's source file
  synchronously inside the test (task 12234). To reproduce, add a scratch
  `setupFiles` entry that wraps `fs.readFileSync` for one path with an
  `Atomics.wait` longer than `testTimeout`, then calls
  `syncBuiltinESMExports()` so named ESM imports see the wrapper.
- **Keep jsdom's CSS cascade out of large fixtures.** For an element it has not
  styled since the last DOM change, jsdom's `getComputedStyle` matches the
  element against its whole default stylesheet and re-parses every matched
  declaration, so a subject that styles hundreds of elements can spend most of
  its test's CPU there, and a starved host bills that to `testTimeout` (task
  13352: 500 `<button>`s, about 750 ms of CPU per run, 155 ms without the
  cascade). When inline styles alone decide what the subject reads, answer from
  them for that one test:
  `vi.spyOn(window, 'getComputedStyle').mockImplementation((el) => (el as HTMLElement).style)`,
  restored with the spy's own `mockRestore` in `onTestFinished`. Keep a
  small-fixture test of the same subject on the real `getComputedStyle`. To
  reproduce, run one test (`-t`) under
  `systemd-run --user --scope --unit=<name>.scope` with a scratch config whose
  extra setup file lowers that scope's quota in `beforeAll`
  (`systemctl --user set-property --runtime <name>.scope CPUQuota=3%`), so
  collection runs at full speed and everything after it is starved. Wall time
  under the quota also grows with host load, so compare before and after in
  alternating runs rather than expecting a fixed verdict.
- **In `shared-modules`, do not rely on fresh module-level state.** A module
  imported by an earlier file in the same worker is already evaluated.
- **Remove globals you set yourself** (`window.foo = …`, `globalThis.bar = …`)
  in teardown. Under vitest's jsdom environment `window` is Node's
  `globalThis`, so it outlives the file. `vi.stubGlobal` / `vi.stubEnv` /
  fake timers / `vi.spyOn` spies are restored for you.
- **Create `vi.fn()` mocks inside a factory or a test, never at module scope
  of a shared helper.** In vitest 3.2.4 `vi.restoreAllMocks()` resets every
  `vi.fn()`, not only spies, to the implementation it was created with. A
  cached helper's module-scope mock would reach the next file without the
  `mockReturnValue` / `mockImplementation` it was configured with.
- **A synthetic event's overridden `target` must be `configurable: true`.**
  solid's delegated document listener redefines `target` during dispatch and
  restores it afterwards; a non-configurable override throws
  `Cannot redefine property: target` (see `MenuBar.test.tsx`).
- **Name test files `*.test.ts` or `*.test.tsx`.** vitest's default `include`
  also picks up `.spec.ts`, `.test.js` and the like, which the partition does
  not list, so the guard fails the run on one.
- **In watch mode**, a file that gains a `vi.mock` call is re-routed only after
  a restart: the partition is computed when the config loads.

## Residual risk

Setup files are still fetched once per test file, and `fresh-modules` files
still re-fetch their module graphs, so worker→host fetch-RPC volume falls only
modestly. The 60 s birpc bound described in `docs/notes/verify-pipeline-knobs.md`
(GUI worker-RPC starvation marker) still applies; reused workers only shrink
its exposure window.

## Re-validating (after a vitest upgrade or a change to the config wiring)

1. **The guard still fires.** The guard checks the project wiring on every
   run, but only while vitest still calls the root project's `globalSetup`
   with a `TestProject`. Copy `gui/vitest.config.ts` to a scratch config, change
   the `shared-modules` `include` to `SHARED_MODULE_TEST_FILES.slice(1)`, and
   run `./node_modules/.bin/vitest run --config <scratch>` from `gui/`. The run
   must fail, naming the dropped file as running in no project.
2. **Order independence.** Run the suite in default order, with five
   `--sequence.shuffle.files` seeds, with `maxForks=1` plus shuffling (maximal
   sharing), and with `DF_VERIFY_ROLE` unset. Any order-dependent failure is a
   real cross-file leak: fix it at its source, never by weakening the routing
   rule.
