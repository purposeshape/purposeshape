/**
 * CI-gated backstop for folding one whole live rail-lengthening run into a
 * verdict per PRD §7 row (task 7388; PRD docs/prds/v0_6/ai-native-editing.md §7
 * leaf ζ).
 *
 * WHY A RUN NEEDS ROWS, NOT JUST PHASES. Every phase grades the B1 base gates —
 * the cells, their freshness and the two pins — and on printer_v01 the
 * freshness gate reds at every phase (owned by #6470). A phase-level pass/fail
 * then says "red" six times and nothing about whether B2, B3, B5 or B7 held.
 * `summarizeRailGateRun` attributes each failure to its row, so one red row
 * cannot hide the verdict of another, and a reading that was never tested can
 * never be reported as a pass.
 *
 * EVERY VERDICT BELOW IS REAL. The cases build payloads in the live shape, run
 * them through the gate module's own `extractGateInputs` and
 * `checkRailLengtheningGate`, and fold what those emit. No verdict object is
 * written by hand, so the fold is exercised on the records the gate really
 * produces, and a change to the gate's vocabulary reaches this suite.
 *
 * ASSERT ON STRUCTURE, NOT PROSE: only the formatRunSummary block pins wording.
 */
import { describe, it, expect } from "vitest";
import {
  PIN_RAIL_SPAN_CELL,
  PIN_TRAVEL_AVAIL_CELL,
  PIN_Y_RAIL_LEN_CELL,
  PIN_YH_MIN_TODAY_CELL,
  RAIL_GATE_PHASES,
  STATUS_VIOLATED,
  TRAVEL_AVAIL_CELL,
  X_RAIL_LEN_CELL,
  Y_RAIL_LEN_CELL,
  checkRailLengtheningGate,
  extractGateInputs,
  formatFailures,
  observeThenExtras,
} from "./railLengtheningGate.mjs";
import { formatRunSummary, summarizeRailGateRun } from "./railLengtheningRun.mjs";

type Failure = { gate: string; tool: string; field?: string; observed: unknown; expected?: unknown };
type Verdict = { ok: boolean; failures: Failure[] };
type Graded = { label: string; inputs: Record<string, unknown>; verdict: Verdict };
type RowVerdict = "pass" | "fail" | "untested";
type PhaseSummary = { label: string; rows: Record<string, RowVerdict>; failures: Failure[] };
type RunSummary = { ok: boolean; phases: PhaseSummary[] };

type PhaseName = keyof typeof RAIL_GATE_PHASES;

/** Departures from the measured state of a phase, one knob per gate input. */
type Perturbation = {
  freshness?: string;
  cells?: Partial<Record<string, number>>;
  railSpanPinStatus?: string;
  activeFile?: string;
  meshCount?: number;
};

const SUBJECT_PATH = "/tmp/reify-rail-lengthening-abc/printer_v01/printer.ri";

/**
 * A complete payload set for `phase` in the live shape, reading what each phase
 * should hold straight off RAIL_GATE_PHASES, so a healthy fixture passes by
 * construction and `perturb` names the one thing a case breaks.
 */
function payloadsFor(phase: PhaseName, perturb: Perturbation = {}) {
  const want = RAIL_GATE_PHASES[phase];
  const freshness = perturb.freshness ?? "final";
  const cells: Record<string, number> = { ...want.cells, ...perturb.cells } as Record<string, number>;
  const railSpanStatus = perturb.railSpanPinStatus ?? want.railSpanPinStatus;
  const railPin = [PIN_RAIL_SPAN_CELL, PIN_Y_RAIL_LEN_CELL, "Printer.o1_pin_slack"];
  const dockPin = [PIN_YH_MIN_TODAY_CELL, PIN_TRAVEL_AVAIL_CELL, "Printer.o1_pin_slack"];
  return {
    phase,
    engineState: {
      meshes: new Array(perturb.meshCount ?? 149).fill({ entity_path: "Printer.a_frame" }),
      values: Object.entries(cells).map(([cell_id, mm]) => ({
        cell_id,
        si_value: mm / 1000,
        freshness,
      })),
      constraints: [
        { node_id: "Printer#constraint[44]", status: want.railSpanPinStatus, parameter_ids: railPin },
        { node_id: "Printer#constraint[45]", status: railSpanStatus, parameter_ids: railPin },
        { node_id: "Printer#constraint[88]", status: want.toolDockPinStatus, parameter_ids: dockPin },
        { node_id: "Printer#constraint[89]", status: want.toolDockPinStatus, parameter_ids: dockPin },
      ],
    },
    storeState: { editor: { activeFile: perturb.activeFile ?? SUBJECT_PATH } },
    source: SOURCE_AFTER_BOTH_EDITS,
    demandDispatch: { dispatch_by_realization: { "AFrame#realization[0]": 1 } },
  };
}

const SOURCE_AFTER_BOTH_EDITS = [
  "pub structure CoreXY {",
  "  param y_rail_len : Length = 1100mm",
  "  let x_rail_len = y_rail_offset * 2",
  "}",
  "pub structure AFrame {",
  "  param rail_span_m : Length = 1100mm",
  "}",
  "",
].join("\n");

/** An `engine_state` whose fields beyond meshes/values are populated and fresh. */
const COVERED_ENGINE_STATE = {
  meshes: [{}],
  values: [{}],
  constraints: [{ node_id: "Printer#constraint[45]" }],
  files: [{ path: "printer.ri" }],
  compile_diagnostics: [],
  tessellation_diagnostics: [],
  stale: false,
  reload_error: null,
};

/** One phase graded exactly as the driver's gradePhase does it, under `label`. */
function graded(
  label: string,
  phase: PhaseName,
  extras: (inputs: Record<string, unknown>) => Record<string, unknown> = () => ({}),
  perturb: Perturbation = {},
): Graded {
  const extraction = extractGateInputs(payloadsFor(phase, perturb)) as {
    inputs: Record<string, unknown>;
    failures: Failure[];
  };
  expect(extraction.failures).toEqual([]);
  const inputs = { ...extraction.inputs, ...extras(extraction.inputs) };
  return { label, inputs, verdict: checkRailLengtheningGate(inputs) as Verdict };
}

// The extra PRD rows, each in the reading shape the driver hands the gate.
const fieldCoverage = (engineState: unknown = COVERED_ENGINE_STATE) => () => ({
  requires: ["fieldCoverage"],
  fieldCoverage: engineState,
});
const idempotentReload = (drift: Record<string, unknown> = {}) => (inputs: Record<string, unknown>) => ({
  requires: ["idempotentReload"],
  idempotentReload: { before: inputs, after: { ...inputs, ...drift } },
});
const sourceCanonical = (literal = "1100mm") => () => ({
  requires: ["sourceCanonical"],
  sourceCanonical: {
    source: SOURCE_AFTER_BOTH_EDITS,
    expected: { [Y_RAIL_LEN_CELL]: literal },
    saveFile: { success: true },
    sourceAfterSave: SOURCE_AFTER_BOTH_EDITS,
  },
});
const rejectionAtomicity = (error: unknown = { error: "has no default expression to rewrite" }) => () => ({
  requires: ["rejectionAtomicity"],
  rejectionAtomicity: [
    {
      tool: `reify_set_parameter(${X_RAIL_LEN_CELL}, 900mm)`,
      error,
      sourceBefore: SOURCE_AFTER_BOTH_EDITS,
      sourceAfter: SOURCE_AFTER_BOTH_EDITS,
    },
  ],
});

/** The driver's six graded observations, in its order and under its labels. */
function liveShapedRun(perturb: Perturbation = {}): Graded[] {
  return [
    graded("baseline", "baseline", fieldCoverage(), perturb),
    graded("after-y-rail", "after-y-rail", fieldCoverage(), perturb),
    graded("after-y-rail (post-debounce)", "after-y-rail", idempotentReload(), perturb),
    graded("after-y-rail (B2 on disk)", "after-y-rail", sourceCanonical(), perturb),
    graded("after-rail-span", "after-rail-span", () => ({
      ...sourceCanonical()(),
      ...fieldCoverage()(),
      requires: ["sourceCanonical", "fieldCoverage"],
    }), perturb),
    graded("after-rail-span (B7 rejections)", "after-rail-span", rejectionAtomicity(), perturb),
  ];
}

const summarize = (graded: unknown) => summarizeRailGateRun(graded) as RunSummary;
const rowsOf = (summary: RunSummary) => summary.phases.map((p) => [p.label, p.rows]);

// ─────────────────────────────────────────────────────────────────────────────

describe("summarizeRailGateRun — (a) a run whose every phase holds", () => {
  it("is ok, and every exercised row of every phase is 'pass'", () => {
    const summary = summarize(liveShapedRun());
    expect(summary.ok).toBe(true);
    for (const phase of summary.phases) {
      expect(Object.values(phase.rows).every((v) => v === "pass")).toBe(true);
      expect(phase.failures).toEqual([]);
    }
  });
});

describe("summarizeRailGateRun — (b) a violated phase does not end the run", () => {
  it("grades every later phase on its own failures when only the baseline goes stale", () => {
    const run = liveShapedRun();
    run[0] = graded("baseline", "baseline", fieldCoverage(), { freshness: "pending" });
    expect(new Set(run[0]!.verdict.failures.map((f) => f.gate))).toEqual(new Set(["stale"]));

    const summary = summarize(run);
    expect(summary.ok).toBe(false);
    expect(rowsOf(summary)).toEqual([
      ["baseline", { B1: "fail", B3: "pass" }],
      ["after-y-rail", { B1: "pass", B3: "pass" }],
      ["after-y-rail (post-debounce)", { B1: "pass", B5: "pass" }],
      ["after-y-rail (B2 on disk)", { B1: "pass", B2: "pass" }],
      ["after-rail-span", { B1: "pass", B2: "pass", B3: "pass" }],
      ["after-rail-span (B7 rejections)", { B1: "pass", B7: "pass" }],
    ]);
  });

  it("reports B1 'fail' and B2 'pass' on a B2-only phase whose sole failure is `stale`", () => {
    const phase = graded("after-y-rail (B2 on disk)", "after-y-rail", sourceCanonical(), {
      freshness: "pending",
    });
    expect(new Set(phase.verdict.failures.map((f) => f.gate))).toEqual(new Set(["stale"]));
    expect(summarize([phase]).phases[0]!.rows).toEqual({ B1: "fail", B2: "pass" });
  });

  it("keeps a red B1 at every phase from hiding the extra rows — the printer_v01 reading", () => {
    const summary = summarize(liveShapedRun({ freshness: "pending" }));
    expect(summary.ok).toBe(false);
    expect(summary.phases).toHaveLength(6);
    for (const phase of summary.phases) {
      const { B1, ...extra } = phase.rows;
      expect(B1).toBe("fail");
      expect(Object.values(extra).every((v) => v === "pass")).toBe(true);
    }
  });

  it("carries each phase's own failure records, so the run keeps the evidence", () => {
    const run = liveShapedRun();
    run[0] = graded("baseline", "baseline", fieldCoverage(), { freshness: "pending" });
    const summary = summarize(run);
    expect(summary.phases[0]!.failures).toEqual(run[0]!.verdict.failures);
    expect(summary.phases[1]!.failures).toEqual([]);
  });
});

describe("summarizeRailGateRun — (c) which rows a phase exercises", () => {
  it("exercises B1 at every phase, and an extra row only where `requires` names it", () => {
    expect(rowsOf(summarize(liveShapedRun())).map(([label, rows]) => [label, Object.keys(rows as object)])).toEqual([
      ["baseline", ["B1", "B3"]],
      ["after-y-rail", ["B1", "B3"]],
      ["after-y-rail (post-debounce)", ["B1", "B5"]],
      ["after-y-rail (B2 on disk)", ["B1", "B2"]],
      ["after-rail-span", ["B1", "B2", "B3"]],
      ["after-rail-span (B7 rejections)", ["B1", "B7"]],
    ]);
  });

  it("exercises B1 alone on a phase that promises no extra row", () => {
    expect(summarize([graded("baseline", "baseline")]).phases[0]!.rows).toEqual({ B1: "pass" });
  });
});

describe("summarizeRailGateRun — (d) each failure kind lands on its row", () => {
  it.each([
    ["value", "B1", graded("p", "baseline", fieldCoverage(), { cells: { [TRAVEL_AVAIL_CELL]: 999 } })],
    ["constraint", "B1", graded("p", "baseline", fieldCoverage(), { railSpanPinStatus: STATUS_VIOLATED })],
    ["stale", "B1", graded("p", "baseline", fieldCoverage(), { freshness: "failed" })],
    ["canonical", "B2", graded("p", "after-y-rail", sourceCanonical("1.1m"))],
    ["coverage", "B3", graded("p", "baseline", fieldCoverage({ ...COVERED_ENGINE_STATE, stale: true }))],
    [
      "reload",
      "B5",
      graded("p", "after-y-rail", idempotentReload({ railSpanPinStatus: "satisfied" })),
    ],
    ["rejection", "B7", graded("p", "after-rail-span", rejectionAtomicity({ success: true }))],
  ])("`%s` fails row %s and leaves the phase's other rows 'pass'", (kind, row, phase) => {
    expect(new Set(phase.verdict.failures.map((f) => f.gate))).toEqual(new Set([kind]));
    const { rows } = summarize([phase]).phases[0]!;
    expect(rows[row]).toBe("fail");
    for (const [other, verdict] of Object.entries(rows)) {
      if (other !== row) expect(verdict).toBe("pass");
    }
  });

  it.each([
    [
      "outage",
      () =>
        graded("p", "after-y-rail", () => ({
          ...sourceCanonical()(),
          sourceCanonical: { ...sourceCanonical()().sourceCanonical, saveFile: { error: "no active file" } },
        })),
    ],
    ["shape", () => graded("p", "baseline", () => ({ ...fieldCoverage()(), source: "" }))],
    ["vacuity", () => graded("p", "baseline", fieldCoverage(), { meshCount: 0 })],
    ["subject", () => graded("p", "baseline", fieldCoverage(), { activeFile: "/tmp/x/dev_capstan.ri" })],
  ])("a never-tested `%s` makes EVERY row of the phase 'untested', never 'pass'", (kind, build) => {
    const phase = build();
    expect(new Set(phase.verdict.failures.map((f) => f.gate))).toEqual(new Set([kind]));
    const { rows } = summarize([phase]).phases[0]!;
    expect(Object.keys(rows).length).toBeGreaterThan(1);
    expect(Object.values(rows).every((v) => v === "untested")).toBe(true);
  });

  it("a never-tested `read-order` makes every row 'untested' too", async () => {
    const extraction = extractGateInputs(payloadsFor("baseline")) as { inputs: Record<string, unknown> };
    // The disarmed spelling: a plain object where a thunk belongs.
    const inputs = await observeThenExtras(() => extraction.inputs, fieldCoverage()() as never);
    const verdict = checkRailLengtheningGate({ ...inputs, requires: ["fieldCoverage"] }) as Verdict;
    expect(verdict.failures.map((f) => f.gate)).toContain("read-order");
    const { rows } = summarize([{ label: "p", inputs, verdict }]).phases[0]!;
    expect(Object.values(rows).every((v) => v === "untested")).toBe(true);
  });

  it("a never-tested kind outranks a tested violation in the same phase", () => {
    // An empty scene makes the stale cells meaningless: the fail it would
    // otherwise report was graded on a reading the gate could not use.
    const phase = graded("p", "baseline", fieldCoverage(), { freshness: "pending", meshCount: 0 });
    expect(new Set(phase.verdict.failures.map((f) => f.gate))).toEqual(new Set(["vacuity", "stale"]));
    expect(summarize([phase]).phases[0]!.rows).toEqual({ B1: "untested", B3: "untested" });
  });
});

describe("summarizeRailGateRun — (e) never throws, and reports junk rather than skipping it", () => {
  it.each([
    ["null", null],
    ["undefined", undefined],
    ["a number", 42],
    ["a string", "baseline"],
    ["an object", { label: "baseline" }],
  ])("returns a not-ok summary for %s", (_name, arg) => {
    const summary = summarize(arg);
    expect(summary.ok).toBe(false);
    expect(Array.isArray(summary.phases)).toBe(true);
  });

  it("is not ok for an EMPTY run — nothing graded is not a pass", () => {
    expect(summarize([])).toEqual({ ok: false, phases: [] });
  });

  it("reports every junk entry as an untested phase, in place", () => {
    const good = graded("baseline", "baseline", fieldCoverage());
    const junk = [
      null,
      42,
      "after-y-rail",
      {},
      { label: "no verdict", inputs: good.inputs },
      { label: "verdict not an object", inputs: good.inputs, verdict: "ok" },
      { label: "ok without failures", inputs: good.inputs, verdict: { ok: true } },
      { label: "ok contradicts failures", inputs: good.inputs, verdict: { ok: false, failures: [] } },
    ];
    const summary = summarize([good, ...junk, good]);
    expect(summary.ok).toBe(false);
    expect(summary.phases).toHaveLength(junk.length + 2);
    expect(summary.phases[0]!.rows).toEqual({ B1: "pass", B3: "pass" });
    expect(summary.phases.at(-1)!.rows).toEqual({ B1: "pass", B3: "pass" });
    for (const phase of summary.phases.slice(1, -1)) {
      expect(typeof phase.label).toBe("string");
      expect(phase.rows["B1"]).toBe("untested");
      expect(Object.values(phase.rows).every((v) => v === "untested")).toBe(true);
      expect(phase.failures.length).toBeGreaterThan(0);
    }
  });

  it("formatRunSummary never throws, for any summary it is handed", () => {
    for (const arg of [null, undefined, 42, "x", {}, { phases: "x" }, { phases: [null, 7, {}] }]) {
      const lines = formatRunSummary(arg as never) as unknown;
      expect(Array.isArray(lines)).toBe(true);
      expect((lines as unknown[]).every((l) => typeof l === "string")).toBe(true);
    }
  });
});

describe("formatRunSummary — the one place the wording is pinned", () => {
  it("prints one line per phase naming each row's verdict, then its failing records", () => {
    const stale = graded("baseline", "baseline", fieldCoverage(), { freshness: "pending" });
    const clean = graded("after-y-rail (B2 on disk)", "after-y-rail", sourceCanonical());
    expect(formatRunSummary(summarize([stale, clean]))).toEqual([
      "phase 'baseline': B1=fail B3=pass",
      ...formatFailures(stale.verdict.failures).map((line: string) => `    - ${line}`),
      "phase 'after-y-rail (B2 on disk)': B1=pass B2=pass",
    ]);
  });

  it("names the run as never graded when no phase was", () => {
    const lines = formatRunSummary(summarize([])) as string[];
    expect(lines.length).toBeGreaterThan(0);
  });
});
