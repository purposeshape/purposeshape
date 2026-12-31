import { appendFileSync } from 'node:fs'
import type { Reporter } from 'vitest/node'

// Tells verify how many tests a vitest run selected and how many it reported,
// for dark-factory's test-count attestation (task 11975). Registered by the
// config of each suite verify runs: gui/vitest.config.ts and
// gui/sidecar/vitest.config.ts.
//
// Inert unless REIFY_VITEST_TEST_COUNTS names a path: verify sets it on each
// step that runs vitest, only when dark-factory asked for an attestation. Then
// each vitest run appends ONE line to that path:
//
//   {"v":1,"modules":[{"project":<project name>,"module":<moduleId>,
//                      "collected":<bool>,"selected":<int>,"reported":<int>}, ...]}
//
// This docblock is the line schema's home; its reader is
// scripts/reify_verify/testcounts.py::vitest_counts. A module's `selected` is
// every test vitest collected in it, `reported` those that finished (any state
// but 'pending'). `collected` is false for a module the run never finished
// ('queued' or 'pending'), for one that failed before collecting a test (an
// import failure), and for one planned at the run's start that the run never
// reported: its test count is unknowable, so the reader withholds the
// attestation rather than guess it.
//
// One line per run, appended, never truncated: scripts/gui-vitest-run.sh may
// re-run a narrowed set of suites after a classified RPC-starvation flake, and
// the reader lets the latest line naming a module win.

/** The variable verify sets to the path the lines go to. */
export const TEST_COUNTS_ENV = 'REIFY_VITEST_TEST_COUNTS'

/**
 * The part of vitest's TestProject this reporter reads. Declared structurally,
 * as the RPC-flake reporter declares its parts; `implements Reporter` below is
 * what makes tsc check vitest's real types against these declarations.
 */
export interface CountedProject {
  readonly name: string
}

/** The part of vitest's TestSpecification this reporter reads: a module planned to run. */
export interface PlannedModule {
  readonly project: CountedProject
  readonly moduleId: string
}

/** The part of vitest's TestCase this reporter reads. */
export interface CountedTest {
  result(): { readonly state: string }
}

/** The part of vitest's TestModule this reporter reads. */
export interface CountedModule extends PlannedModule {
  state(): string
  errors(): ReadonlyArray<unknown>
  readonly children: { allTests(): Iterable<CountedTest> }
}

/** One module's entry in a line. */
export interface ModuleCounts {
  readonly project: string
  readonly module: string
  readonly collected: boolean
  readonly selected: number
  readonly reported: number
}

/** Everything the reporter touches outside itself, injectable for testing. */
export interface CountsReporterOutput {
  countsPath: string | undefined
  append: (path: string, contents: string) => void
  warn: (message: string) => void
}

/** The module states that mean the run finished the module (vitest's TestModuleState). */
const TERMINAL_MODULE_STATES: ReadonlySet<string> = new Set(['passed', 'failed', 'skipped'])

const keyOf = (module: PlannedModule): string => JSON.stringify([module.project.name, module.moduleId])

const countsOf = (module: CountedModule): ModuleCounts => {
  const tests = Array.from(module.children.allTests())
  return {
    project: module.project.name,
    module: module.moduleId,
    collected:
      TERMINAL_MODULE_STATES.has(module.state()) && (tests.length > 0 || module.errors().length === 0),
    selected: tests.length,
    reported: tests.filter((test) => test.result().state !== 'pending').length,
  }
}

const neverCollected = (module: PlannedModule): ModuleCounts => ({
  project: module.project.name,
  module: module.moduleId,
  collected: false,
  selected: 0,
  reported: 0,
})

export default class VitestTestCountsReporter implements Reporter {
  private readonly out: CountsReporterOutput
  private planned: readonly PlannedModule[] = []

  constructor(output: Partial<CountsReporterOutput> = {}) {
    this.out = {
      countsPath: 'countsPath' in output ? output.countsPath : process.env[TEST_COUNTS_ENV] || undefined,
      // Synchronous by requirement: vitest may exit as soon as the last
      // reporter hook returns, and a deferred write would be lost.
      append: output.append ?? appendFileSync,
      warn: output.warn ?? ((message) => process.stderr.write(`${message}\n`)),
    }
  }

  onTestRunStart(specifications: ReadonlyArray<PlannedModule>): void {
    this.planned = [...specifications]
  }

  /** vitest's own hook signature; only the modules decide the counts. */
  onTestRunEnd(
    testModules: ReadonlyArray<CountedModule>,
    _unhandledErrors: ReadonlyArray<unknown> = [],
    _reason?: string,
  ): void {
    const path = this.out.countsPath
    if (!path) return
    // A counting reporter must never be the thing that fails a run: an
    // unwritable path leaves no line, which the reader takes as "unknown".
    try {
      const seen = new Set(testModules.map(keyOf))
      const modules = [
        ...testModules.map(countsOf),
        ...this.planned.filter((module) => !seen.has(keyOf(module))).map(neverCollected),
      ]
      this.out.append(path, `${JSON.stringify({ v: 1, modules })}\n`)
    } catch (error) {
      this.out.warn(`VitestTestCountsReporter: could not record the test counts: ${String(error)}`)
    }
  }
}
