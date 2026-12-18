import { describe, it, expect } from 'vitest'
import VitestConfirmFailedReporter, {
  CONFIRM_EVENTS_ENV,
  type ReportedCase,
  type ReportedModule,
} from '../../vitest-confirm-failed-reporter'

// The reporter that streams the gui vitest run's progress, one JSON event line
// per hook, so verify can name the run's failing tests for --confirm-failed
// even when a wall kill ends vitest before its run end (task 12227). Driven
// through its public hooks with synthetic modules and injected IO: no test here
// touches a disk, and every one injects `append`, because a verify run that
// records exports REIFY_VITEST_CONFIRM_EVENTS to this very process.

const ROOT = '/lane/gui'
const EVENTS = '/tmp/confirm-events.jsonl'

/** A synthetic stand-in for vitest's TestModule, satisfying ReportedModule. */
const testModule = (
  moduleId: string,
  opts: { state?: string; errors?: readonly string[] } = {},
): ReportedModule => ({
  moduleId,
  state: () => opts.state ?? 'passed',
  errors: () => (opts.errors ?? []).map((message) => ({ message })),
})

/** A synthetic stand-in for vitest's TestCase, satisfying ReportedCase. */
const testCase = (module: ReportedModule, fullName: string, state = 'pending'): ReportedCase => ({
  module,
  fullName,
  result: () => ({ state }),
})

interface Recorder {
  readonly reporter: VitestConfirmFailedReporter
  readonly appends: { path: string; contents: string }[]
  readonly warnings: string[]
}

const recordingReporter = (
  append?: (path: string, contents: string) => void,
): Recorder => {
  const appends: { path: string; contents: string }[] = []
  const warnings: string[] = []
  const reporter = new VitestConfirmFailedReporter({
    eventsPath: EVENTS,
    rootDir: ROOT,
    append: append ?? ((path, contents) => appends.push({ path, contents })),
    warn: (message) => warnings.push(message),
  })
  return { reporter, appends, warnings }
}

/** The one event the single append made, parsed, after checking its framing. */
const onlyEvent = (appends: { path: string; contents: string }[]) => {
  expect(appends).toHaveLength(1)
  expect(appends[0].path).toBe(EVENTS)
  return JSON.parse(appends[0].contents)
}

/** Every hook once, in the order vitest calls them for a one-test module. */
const everyHook = (reporter: VitestConfirmFailedReporter) => {
  const module = testModule(`${ROOT}/src/__tests__/a.test.ts`, { state: 'failed' })
  const test = testCase(module, 'suite > fails', 'failed')
  reporter.onTestRunStart([])
  reporter.onTestModuleStart(module)
  reporter.onTestCaseReady(test)
  reporter.onTestCaseResult(test)
  reporter.onTestModuleEnd(module)
  reporter.onTestRunEnd([module], [], 'failed')
}

describe('VitestConfirmFailedReporter', () => {
  it('appends nothing without an events path', () => {
    const saved = process.env[CONFIRM_EVENTS_ENV]
    delete process.env[CONFIRM_EVENTS_ENV]
    try {
      const appends: string[] = []
      const reporter = new VitestConfirmFailedReporter({
        rootDir: ROOT,
        append: (path) => appends.push(path),
      })
      everyHook(reporter)
      expect(appends).toEqual([])
    } finally {
      if (saved !== undefined) process.env[CONFIRM_EVENTS_ENV] = saved
    }
  })

  it('reads the events path from REIFY_VITEST_CONFIRM_EVENTS', () => {
    const saved = process.env[CONFIRM_EVENTS_ENV]
    process.env[CONFIRM_EVENTS_ENV] = '/tmp/from-env.jsonl'
    try {
      const appends: string[] = []
      const reporter = new VitestConfirmFailedReporter({
        rootDir: ROOT,
        append: (path) => appends.push(path),
      })
      reporter.onTestRunStart([])
      expect(appends).toEqual(['/tmp/from-env.jsonl'])
    } finally {
      if (saved === undefined) delete process.env[CONFIRM_EVENTS_ENV]
      else process.env[CONFIRM_EVENTS_ENV] = saved
    }
  })

  it('appends a run_start line at the run start', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestRunStart([])
    expect(appends).toEqual([{ path: EVENTS, contents: '{"v":1,"event":"run_start"}\n' }])
  })

  it('appends a module_start line naming the module relative to the gui root', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestModuleStart(testModule(`${ROOT}/src/__tests__/a.test.ts`))
    expect(appends).toEqual([
      { path: EVENTS, contents: '{"v":1,"event":"module_start","module":"src/__tests__/a.test.ts"}\n' },
    ])
  })

  it('keeps a module outside the gui root verbatim', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestModuleStart(testModule('/elsewhere/b.test.ts'))
    expect(onlyEvent(appends)).toEqual({ v: 1, event: 'module_start', module: '/elsewhere/b.test.ts' })
  })

  it('does not strip a root that is only a prefix of a directory name', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestModuleStart(testModule(`${ROOT}-other/c.test.ts`))
    expect(onlyEvent(appends).module).toBe(`${ROOT}-other/c.test.ts`)
  })

  it('appends a test_start line with the module and the full test name', () => {
    const { reporter, appends } = recordingReporter()
    const module = testModule(`${ROOT}/src/__tests__/a.test.ts`)
    reporter.onTestCaseReady(testCase(module, 'outer > inner > runs'))
    expect(onlyEvent(appends)).toEqual({
      v: 1,
      event: 'test_start',
      module: 'src/__tests__/a.test.ts',
      test: 'outer > inner > runs',
    })
  })

  it('appends a test_end line carrying the result state', () => {
    for (const state of ['failed', 'passed']) {
      const { reporter, appends } = recordingReporter()
      const module = testModule(`${ROOT}/src/__tests__/a.test.ts`)
      reporter.onTestCaseResult(testCase(module, 'outer > runs', state))
      expect(onlyEvent(appends)).toEqual({
        v: 1,
        event: 'test_end',
        module: 'src/__tests__/a.test.ts',
        test: 'outer > runs',
        state,
      })
    }
  })

  it('appends a module_end line with the state and the count of module errors', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestModuleEnd(
      testModule(`${ROOT}/src/__tests__/a.test.ts`, {
        state: 'failed',
        errors: ['Failed to load url ./missing', 'afterAll hook failed'],
      }),
    )
    expect(onlyEvent(appends)).toEqual({
      v: 1,
      event: 'module_end',
      module: 'src/__tests__/a.test.ts',
      state: 'failed',
      errors: 2,
    })
  })

  it('appends a run_end line with the reason and the count of unhandled errors', () => {
    const { reporter, appends } = recordingReporter()
    reporter.onTestRunEnd([], [{ message: 'boom' }], 'interrupted')
    expect(onlyEvent(appends)).toEqual({ v: 1, event: 'run_end', reason: 'interrupted', unhandled_errors: 1 })
  })

  it('appends each line during its hook, one complete JSON object per line', () => {
    const appends: { path: string; contents: string }[] = []
    const reporter = new VitestConfirmFailedReporter({
      eventsPath: EVENTS,
      rootDir: ROOT,
      append: (path, contents) => appends.push({ path, contents }),
      warn: () => {},
    })
    const module = testModule(`${ROOT}/src/__tests__/a.test.ts`, { state: 'failed' })
    const test = testCase(module, 'fails', 'failed')
    // A wall kill may land right after any hook returns, so every hook's line
    // must already have been handed to the synchronous append by then.
    const hooks: Array<[string, () => unknown]> = [
      ['run_start', () => reporter.onTestRunStart([])],
      ['module_start', () => reporter.onTestModuleStart(module)],
      ['test_start', () => reporter.onTestCaseReady(test)],
      ['test_end', () => reporter.onTestCaseResult(test)],
      ['module_end', () => reporter.onTestModuleEnd(module)],
      ['run_end', () => reporter.onTestRunEnd([module], [], 'failed')],
    ]
    hooks.forEach(([event, hook], index) => {
      expect(hook()).toBeUndefined()
      expect(appends).toHaveLength(index + 1)
      const { contents } = appends[index]
      expect(contents.endsWith('\n')).toBe(true)
      expect(contents.indexOf('\n')).toBe(contents.length - 1)
      expect(JSON.parse(contents).event).toBe(event)
    })
  })

  it('survives a failing append and warns once instead', () => {
    const { reporter, warnings } = recordingReporter(() => {
      throw new Error('ENOSPC: no space left on device')
    })
    expect(() => everyHook(reporter)).not.toThrow()
    expect(warnings).toHaveLength(1)
    expect(warnings[0]).toContain('ENOSPC')
  })
})
