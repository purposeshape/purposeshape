# GUI vitest: shared fork workers (task 7642)

The gui suite (`gui/vitest.config.ts`) runs the test files that can share a
fork worker in a handful of reused ones, and every other file in a fork of its
own. This note covers the mechanism, why a per-file hook is needed, and the
rules for gui test authors. Measured against vitest **4.1.12** (#9248); a vitest
major upgrade must revisit all of it.

## Mechanism

- **Two projects, and `isolate` is set on each.** vitest 4 has no worker reuse
  for isolated files: an isolated file never takes over another file's worker
  (`isEqualRunner` in the pool throws on one).
  - `shared-modules` (`isolate: false`): an explicit `include` list of test
    files with no module-registry `vi` call. Files that run in one worker share
    its cached modules **and its jsdom**: one `window`, one `document`. vitest
    sets a worker's environment up once, when the worker starts.
  - `fresh-modules` (`isolate: true`): every other test file. Each gets its own
    fork, with its own module graph and its own jsdom.
- **A worker is kept only while the next queued file is a `shared-modules`
  one.** vitest's default order groups files by project, so the shared workers
  serve the whole project. An order that interleaves the projects ends a worker
  after a few files.
- **`maxWorkers` is set at the root, and both projects inherit it**: 4 under any
  verify role (`gui/vitest-verify-lane.ts`), nCPU-1 otherwise. A verify run
  therefore starts 4 shared workers and one fork per `fresh-modules` file.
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

## Why the per-file hook exists

A reused worker needs two things done for every file that runs in it, which a
fresh fork gets for free:

1. **Cleanup after each test.** `@solidjs/testing-library` registers
   `afterEach(cleanup)` when its entry module is evaluated, so only the first
   file in a worker would get it. `gui/vitest.config.ts` sets
   `STL_SKIP_AUTO_CLEANUP` in `test.env` to turn that hook off, which leaves
   the setup file's registration as the only one.
2. **The mock and global baseline.** `restoreGlobalBaseline`
   (`gui/vitest-shared-worker.ts`) undoes what a file left behind through
   vitest's own APIs: fake timers, `vi.stubGlobal`, `vi.stubEnv`, `vi.spyOn`
   spies, and the calls and configured implementations of every `vi.fn()`.

`gui/vitest.setup.ts` registers both, as `afterEach(cleanup)` and
`afterAll(restoreGlobalBaseline)`, in its **body**, because vitest re-runs a
setup file once per test file but keeps the setup file's imports cached
(`importFile` in vitest's test runner invalidates only the setup file itself).

Nothing re-points code that captured `document` at import, such as
testing-library's `screen` or solid's delegated events, because the worker's one
document is the one they captured. If a later vitest builds an environment per
file again, as 3.2.4 did, clicks in every file after a worker's first stop
reaching their handlers.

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
- **In `shared-modules`, undo DOM you add outside `render()`.** A node,
  attribute, style or listener you put on `document`, `document.body` or
  `window` outlives the file: the next one runs in the same document.
- **Remove globals you set yourself** (`window.foo = …`, `globalThis.bar = …`)
  in teardown. Under vitest's jsdom environment `window` is Node's
  `globalThis`, so it outlives the file. `vi.stubGlobal` / `vi.stubEnv` /
  fake timers / `vi.spyOn` spies are restored for you.
- **Create `vi.fn()` mocks inside a factory or a test, never at module scope
  of a shared helper.** `restoreGlobalBaseline` resets every `vi.fn()` to the
  implementation it was created with. A cached helper's module-scope mock
  reaches the next file without the `mockReturnValue` / `mockImplementation` it
  was configured with.
- **`vi.restoreAllMocks()` restores only `vi.spyOn` spies in vitest 4.** To
  clear a `vi.fn()` between tests, call `vi.resetAllMocks()` or the mock's own
  `mockReset()`.
- **Give a mock that is called with `new` a `function` implementation**, as
  `Viewport.test.tsx` does for three's `Box3`. vitest 4 calls the
  implementation with `new` too, and an arrow function throws there.
- **Type a mock held in a variable by the slot it fills**, as in
  `Mock<CommandPaletteProps['onClose']>`. `ReturnType<typeof vi.fn>` is a type
  no callback slot accepts in vitest 4, and `npm run typecheck` rejects it.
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

Each `fresh-modules` file boots a fork and a jsdom, so a run costs about 1.7
times the CPU it did on vitest 3.2.4, which reset a reused worker's modules
instead. A starved host therefore makes the suite slower, and can still push a
single test past its own `testTimeout`. It no longer fails whole suites, because
vitest 4 puts no time bound on a worker's calls to the vitest process. vitest
still hardcodes how long a worker may take to start and to stop. Figures and
bounds:
`docs/notes/verify-pipeline-knobs.md` § "GUI vitest under host starvation".

## Re-validating (after a vitest upgrade or a change to the config wiring)

1. **The guard still fires.** The guard checks the project wiring on every
   run, but only while vitest still calls the root project's `globalSetup`
   with a `TestProject`. Copy `gui/vitest.config.ts` to a scratch config, change
   the `shared-modules` `include` to `SHARED_MODULE_TEST_FILES.slice(1)`, and
   run `./node_modules/.bin/vitest run --config <scratch>` from `gui/`. The run
   must fail, naming the dropped file as running in no project.
2. **Order independence.** Run, with `DF_VERIFY_ROLE` unset except where noted:
   - the full suite in default order, and again with `DF_VERIFY_ROLE=task`;
   - `--project shared-modules --sequence.shuffle.files --sequence.seed=<n>`
     with five seeds. Keep `--project`: a full-suite shuffle interleaves the
     projects, so few files share a worker and it tests little;
   - the same with `--maxWorkers=1`, two seeds: all files in one worker, the
     most sharing there can be. A verify role's own cap overrides that flag,
     which is why the role must be unset.

   An order-dependent failure is a real cross-file leak: fix it at its source,
   never by weakening the routing rule.
