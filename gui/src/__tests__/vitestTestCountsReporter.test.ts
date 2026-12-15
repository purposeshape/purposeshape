import { describe, it, expect } from 'vitest'
import VitestTestCountsReporter, {
  TEST_COUNTS_ENV,
  type CountedModule,
  type PlannedModule,
} from '../../vitest-test-counts-reporter'

// The reporter that tells verify how many gui tests a vitest run selected and
// reported, for dark-factory's test-count attestation (task 11975). Driven
// through its public hooks with synthetic modules and injected IO: no test here
// touches a disk, and every one injects `append`, because a verify run that
// attests exports REIFY_VITEST_TEST_COUNTS to this very process.

const ROOT = '/lane/gui'

const planned = (moduleId: string, project = 'shared'): PlannedModule => ({
  project: { name: project },
  moduleId,
})

/** A synthetic stand-in for vitest's TestModule, satisfying CountedModule. */
const testModule = (
  moduleId: string,
  opts: { state?: string; tests?: readonly string[]; errors?: readonly string[]; project?: string } = {},
): CountedModule => ({
  project: { name: opts.project ?? 'shared' },
  moduleId,
  state: () => opts.state ?? 'passed',
  errors: () => (opts.errors ?? []).map((message) => ({ message })),
  children: { allTests: () => (opts.tests ?? []).map((state) => ({ result: () => ({ state }) })) },
})

interface Recorder {
  readonly reporter: VitestTestCountsReporter
  readonly appends: { path: string; contents: string }[]
  readonly warnings: string[]
}

const recordingReporter = (
  countsPath: string | undefined = '/tmp/counts.jsonl',
  append?: (path: string, contents: string) => void,
): Recorder => {
  const appends: { path: string; contents: string }[] = []
  const warnings: string[] = []
  const reporter = new VitestTestCountsReporter({
    countsPath,
    append: append ?? ((path, contents) => appends.push({ path, contents })),
    warn: (message) => warnings.push(message),
  })
  return { reporter, appends, warnings }
}

/** One run: the planned specifications, then the modules vitest reported. */
const run = (reporter: VitestTestCountsReporter, plan: PlannedModule[], modules: CountedModule[]) => {
  reporter.onTestRunStart(plan)
  reporter.onTestRunEnd(modules, [], 'passed')
}

const linesOf = (appends: { contents: string }[]) =>
  appends.flatMap(({ contents }) => contents.split('\n').filter((line) => line !== ''))

const entriesOf = (contents: string) => {
  const record = JSON.parse(contents)
  expect(record.v).toBe(1)
  return record.modules
}

describe('VitestTestCountsReporter', () => {
  it('appends nothing without a counts path', () => {
    const saved = process.env[TEST_COUNTS_ENV]
    delete process.env[TEST_COUNTS_ENV]
    try {
      const appends: string[] = []
      const reporter = new VitestTestCountsReporter({ append: (path) => appends.push(path) })
      run(reporter, [planned(`${ROOT}/a.test.ts`)], [testModule(`${ROOT}/a.test.ts`, { tests: ['passed'] })])
      expect(appends).toEqual([])
    } finally {
      if (saved !== undefined) process.env[TEST_COUNTS_ENV] = saved
    }
  })

  it('reads the counts path from REIFY_VITEST_TEST_COUNTS', () => {
    const saved = process.env[TEST_COUNTS_ENV]
    process.env[TEST_COUNTS_ENV] = '/tmp/from-env.jsonl'
    try {
      const appends: string[] = []
      const reporter = new VitestTestCountsReporter({ append: (path) => appends.push(path) })
      run(reporter, [], [testModule(`${ROOT}/a.test.ts`, { tests: ['passed'] })])
      expect(appends).toEqual(['/tmp/from-env.jsonl'])
    } finally {
      if (saved === undefined) delete process.env[TEST_COUNTS_ENV]
      else process.env[TEST_COUNTS_ENV] = saved
    }
  })

  it('appends exactly one line per run, one entry per module', () => {
    const { reporter, appends } = recordingReporter()
    run(
      reporter,
      [planned(`${ROOT}/a.test.ts`), planned(`${ROOT}/b.test.ts`, 'fresh')],
      [
        testModule(`${ROOT}/a.test.ts`, { tests: ['passed', 'passed'] }),
        testModule(`${ROOT}/b.test.ts`, { tests: ['passed'], project: 'fresh' }),
      ],
    )
    expect(appends).toHaveLength(1)
    expect(appends[0].path).toBe('/tmp/counts.jsonl')
    expect(appends[0].contents.endsWith('\n')).toBe(true)
    expect(linesOf(appends)).toHaveLength(1)
    expect(entriesOf(appends[0].contents)).toEqual([
      { project: 'shared', module: `${ROOT}/a.test.ts`, collected: true, selected: 2, reported: 2 },
      { project: 'fresh', module: `${ROOT}/b.test.ts`, collected: true, selected: 1, reported: 1 },
    ])
  })

  it('selects every test of a module and reports every one that finished', () => {
    const { reporter, appends } = recordingReporter()
    run(reporter, [], [testModule(`${ROOT}/a.test.ts`, { tests: ['passed', 'failed', 'skipped', 'pending'] })])
    expect(entriesOf(appends[0].contents)).toEqual([
      { project: 'shared', module: `${ROOT}/a.test.ts`, collected: true, selected: 4, reported: 3 },
    ])
  })

  it('marks a module that failed to load as never collected', () => {
    const { reporter, appends } = recordingReporter()
    run(reporter, [], [
      testModule(`${ROOT}/a.test.ts`, { state: 'failed', errors: ['Failed to load url ./missing'] }),
    ])
    expect(entriesOf(appends[0].contents)).toEqual([
      { project: 'shared', module: `${ROOT}/a.test.ts`, collected: false, selected: 0, reported: 0 },
    ])
  })

  it('keeps a failed module whose tests ran as collected', () => {
    const { reporter, appends } = recordingReporter()
    run(reporter, [], [
      testModule(`${ROOT}/a.test.ts`, { state: 'failed', tests: ['failed'], errors: ['afterAll hook failed'] }),
    ])
    expect(entriesOf(appends[0].contents)[0].collected).toBe(true)
  })

  it('marks a module the run never finished as never collected', () => {
    for (const state of ['queued', 'pending']) {
      const { reporter, appends } = recordingReporter()
      run(reporter, [], [testModule(`${ROOT}/a.test.ts`, { state, tests: ['pending'] })])
      expect(entriesOf(appends[0].contents)[0].collected).toBe(false)
    }
  })

  it('records a planned module the run never reported as never collected', () => {
    const { reporter, appends } = recordingReporter()
    run(
      reporter,
      [planned(`${ROOT}/a.test.ts`), planned(`${ROOT}/b.test.ts`)],
      [testModule(`${ROOT}/a.test.ts`, { tests: ['passed'] })],
    )
    expect(entriesOf(appends[0].contents)).toEqual([
      { project: 'shared', module: `${ROOT}/a.test.ts`, collected: true, selected: 1, reported: 1 },
      { project: 'shared', module: `${ROOT}/b.test.ts`, collected: false, selected: 0, reported: 0 },
    ])
  })

  it('appends a second line for a second run and never truncates', () => {
    const { reporter, appends } = recordingReporter()
    run(reporter, [planned(`${ROOT}/a.test.ts`)], [testModule(`${ROOT}/a.test.ts`, { tests: ['failed'] })])
    run(reporter, [planned(`${ROOT}/a.test.ts`)], [testModule(`${ROOT}/a.test.ts`, { tests: ['passed'] })])
    expect(appends).toHaveLength(2)
    expect(linesOf(appends)).toHaveLength(2)
    expect(entriesOf(appends[1].contents)).toEqual([
      { project: 'shared', module: `${ROOT}/a.test.ts`, collected: true, selected: 1, reported: 1 },
    ])
  })

  it('survives a failing append and warns instead', () => {
    const { reporter, warnings } = recordingReporter('/tmp/counts.jsonl', () => {
      throw new Error('ENOSPC: no space left on device')
    })
    expect(() =>
      run(reporter, [], [testModule(`${ROOT}/a.test.ts`, { tests: ['passed'] })]),
    ).not.toThrow()
    expect(warnings.join('\n')).toContain('ENOSPC')
  })
})
