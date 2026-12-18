import { appendFileSync } from 'node:fs'
import type { Reporter } from 'vitest/node'

// Streams the gui vitest run's progress so verify can name the run's failing
// tests for --confirm-failed (task 12227).
//
// Inert unless REIFY_VITEST_CONFIRM_EVENTS names a path: verify sets it on the
// gui vitest step only in a run that records for --confirm-failed. Then each
// hook appends ONE line to that path:
//
//   {"v":1,"event":"run_start"}
//   {"v":1,"event":"module_start","module":<module>}
//   {"v":1,"event":"test_start","module":<module>,"test":<full name>}
//   {"v":1,"event":"test_end","module":<module>,"test":<full name>,"state":<result state>}
//   {"v":1,"event":"module_end","module":<module>,"state":<module state>,"errors":<int>}
//   {"v":1,"event":"run_end","reason":<run end reason>,"unhandled_errors":<int>}
//
// <module> is the module's id relative to the gui root (vitest's cwd), or the
// id verbatim when it lies outside it; <full name> is the test's suite path and
// name joined by " > ". `errors` counts the module's own errors (an import or
// hook failure), `unhandled_errors` the run's unhandled ones. This docblock is
// the line schema's home; its reader is scripts/reify_verify/vitestrecord.py.
//
// One line per event, appended as it happens, because a wall kill ends vitest
// before onTestRunEnd: what is on disk by then is all the reader gets.

/** The variable verify sets to the path the event lines go to. */
export const CONFIRM_EVENTS_ENV = 'REIFY_VITEST_CONFIRM_EVENTS'

/**
 * The part of vitest's TestModule this reporter reads. Declared structurally,
 * as the other gui reporters declare their parts; `implements Reporter` below
 * is what makes tsc check vitest's real types against these declarations.
 */
export interface ReportedModule {
  readonly moduleId: string
  state(): string
  errors(): ReadonlyArray<unknown>
}

/** The part of vitest's TestCase this reporter reads. */
export interface ReportedCase {
  readonly module: { readonly moduleId: string }
  readonly fullName: string
  result(): { readonly state: string }
}

/** Everything the reporter touches outside itself, injectable for testing. */
export interface ConfirmReporterOutput {
  eventsPath: string | undefined
  rootDir: string
  append: (path: string, contents: string) => void
  warn: (message: string) => void
}

export default class VitestConfirmFailedReporter implements Reporter {
  private readonly out: ConfirmReporterOutput
  private warned = false

  constructor(output: Partial<ConfirmReporterOutput> = {}) {
    this.out = {
      eventsPath:
        'eventsPath' in output ? output.eventsPath : process.env[CONFIRM_EVENTS_ENV] || undefined,
      rootDir: output.rootDir ?? process.cwd(),
      // Synchronous by requirement: a line must be on disk when its hook
      // returns, or a kill right after it loses the line.
      append: output.append ?? appendFileSync,
      warn: output.warn ?? ((message) => process.stderr.write(`${message}\n`)),
    }
  }

  private moduleOf(moduleId: string): string {
    const root = this.out.rootDir
    return moduleId.startsWith(`${root}/`) ? moduleId.slice(root.length + 1) : moduleId
  }

  /**
   * A recording reporter must never be the thing that fails a run: an
   * unwritable path leaves a short stream, which the reader still bounds by
   * the step's exit status. One warning is enough to say so.
   */
  private emit(event: Record<string, unknown>): void {
    const path = this.out.eventsPath
    if (!path) return
    try {
      this.out.append(path, `${JSON.stringify({ v: 1, ...event })}\n`)
    } catch (error) {
      if (this.warned) return
      this.warned = true
      this.out.warn(`VitestConfirmFailedReporter: could not record a confirm event: ${String(error)}`)
    }
  }

  /** vitest's own hook signature; the specifications do not enter the stream. */
  onTestRunStart(_specifications: ReadonlyArray<unknown> = []): void {
    this.emit({ event: 'run_start' })
  }

  onTestModuleStart(module: ReportedModule): void {
    this.emit({ event: 'module_start', module: this.moduleOf(module.moduleId) })
  }

  onTestCaseReady(test: ReportedCase): void {
    this.emit({ event: 'test_start', module: this.moduleOf(test.module.moduleId), test: test.fullName })
  }

  onTestCaseResult(test: ReportedCase): void {
    this.emit({
      event: 'test_end',
      module: this.moduleOf(test.module.moduleId),
      test: test.fullName,
      state: test.result().state,
    })
  }

  onTestModuleEnd(module: ReportedModule): void {
    this.emit({
      event: 'module_end',
      module: this.moduleOf(module.moduleId),
      state: module.state(),
      errors: module.errors().length,
    })
  }

  onTestRunEnd(
    _testModules: ReadonlyArray<unknown>,
    unhandledErrors: ReadonlyArray<unknown> = [],
    reason?: string,
  ): void {
    this.emit({ event: 'run_end', reason: reason ?? null, unhandled_errors: unhandledErrors.length })
  }
}
