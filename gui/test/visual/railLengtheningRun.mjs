/**
 * Fold one whole live rail-lengthening run into a verdict per PRD §7 row
 * (task 7388; PRD docs/prds/v0_6/ai-native-editing.md §7 leaf ζ).
 *
 * WHY ROWS. `./railLengtheningGate.mjs` decides ONE observation, and a phase is
 * ok only when every gate it graded held. Every phase grades the base gates, so
 * one red base gate reds every phase, and a list of phase verdicts can no longer
 * say whether B2, B3, B5 or B7 held. This module attributes each failure to the
 * row it is evidence about, through the gate module's own vocabulary
 * (`PRD_ROW_OF_GATE`, `PRD_ROW_OF_REQUIRES`), so a row reads `fail` only where
 * it was tested and violated. A base-gate failure is evidence about one more
 * row only where the phase observes after that row's own action
 * (`REQUIRES_OBSERVED_AFTER`: B7, whose refused writes precede the reading).
 *
 * NEVER A PASS ON A READING THAT COULD NOT BE USED. A failure whose kind maps to
 * `NEVER_TESTED` makes every row of its phase `untested`, outranking any `fail`
 * beside it: a violation graded on an unusable reading is no evidence either.
 * `untestedReadings` is that one classification, and the driver stops on it.
 * An entry that is not a gradePhase result at all is reported in place, never
 * skipped, so a run cannot shrink to its clean phases.
 *
 * PLAIN ESM, free of builtin-module imports, for the gate module's reason: the
 * bare-node live driver and the vitest suite (`./railLengtheningRun.test.ts`)
 * both load it. It imports downward from the gate module and nothing imports it
 * back.
 */

import {
  BASE_PRD_ROW,
  NEVER_TESTED,
  PRD_ROW_OF_GATE,
  PRD_ROW_OF_REQUIRES,
  REQUIRES_OBSERVED_AFTER,
  formatFailures,
} from "./railLengtheningGate.mjs";

/** A row's verdict for one phase. */
const PASS = "pass";
const FAIL = "fail";
const UNTESTED = "untested";

/** Every PRD row a phase can exercise, in the order a summary lists them. */
const ROW_ORDER = Object.freeze(
  [...new Set(Object.values(PRD_ROW_OF_GATE))].filter((row) => row !== NEVER_TESTED).sort(),
);

/** What a junk run entry should have been; rendered by `formatFailures`. */
const GRADED_ENTRY = "a gradePhase result {label, inputs, verdict: {ok, failures}} whose ok agrees with its failures";

/**
 * @typedef {'pass'|'fail'|'untested'} RailRowVerdict
 *
 * @typedef {object} RailPhaseSummary
 * @property {string} label                          The label the driver graded it under.
 * @property {Record<string, RailRowVerdict>} rows   Each row the phase exercised.
 * @property {object[]} failures                     The phase's failure records, unchanged.
 *
 * @typedef {object} RailRunSummary
 * @property {boolean} ok   True only when the run graded at least one phase and
 *                          every row of every phase passed.
 * @property {RailPhaseSummary[]} phases  One per entry, in run order.
 */

function asObject(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v) ? /** @type {any} */ (v) : null;
}

function hasOwn(table, key) {
  return typeof key === "string" && Object.prototype.hasOwnProperty.call(table, key);
}

/** The row `failure` is evidence about; an unrecognised record is evidence about none. */
function rowOfFailure(failure) {
  const gate = asObject(failure)?.gate;
  return hasOwn(PRD_ROW_OF_GATE, gate) ? PRD_ROW_OF_GATE[gate] : NEVER_TESTED;
}

/**
 * The records in `failures` that are evidence about no PRD row: the reading
 * they came from could not be used. The live driver stops a run on any
 * non-empty result, because the engine's state is then unknown.
 *
 * Never throws; a non-array yields `[]`.
 *
 * @param {unknown} failures
 * @returns {unknown[]}
 */
export function untestedReadings(failures) {
  if (!Array.isArray(failures)) return [];
  return failures.filter((failure) => rowOfFailure(failure) === NEVER_TESTED);
}

/**
 * Grade the rows one observation exercised: the base row always, each row its
 * `requires` promised, and any row a failure names even unpromised. A base-gate
 * failure fails the base row and every promised row observed after its own
 * action (`REQUIRES_OBSERVED_AFTER`).
 */
function summarizePhase(label, inputs, failures) {
  const exercised = new Set([BASE_PRD_ROW]);
  const baseRows = [BASE_PRD_ROW];
  const promised = asObject(inputs)?.requires;
  for (const name of Array.isArray(promised) ? promised : []) {
    if (!hasOwn(PRD_ROW_OF_REQUIRES, name)) continue;
    exercised.add(PRD_ROW_OF_REQUIRES[name]);
    if (REQUIRES_OBSERVED_AFTER.includes(name)) baseRows.push(PRD_ROW_OF_REQUIRES[name]);
  }
  const failedRows = new Set(
    failures.flatMap((failure) => {
      const row = rowOfFailure(failure);
      return row === BASE_PRD_ROW ? baseRows : [row];
    }),
  );
  for (const row of failedRows) if (row !== NEVER_TESTED) exercised.add(row);
  const unusable = untestedReadings(failures).length > 0;

  /** @type {Record<string, RailRowVerdict>} */
  const rows = {};
  for (const row of ROW_ORDER) {
    if (!exercised.has(row)) continue;
    rows[row] = unusable ? UNTESTED : failedRows.has(row) ? FAIL : PASS;
  }
  return { label, rows, failures: [...failures] };
}

/** `entry` as `{label, inputs, failures}` when it is a well-formed gradePhase result, else null. */
function readGradedEntry(entry) {
  const src = asObject(entry);
  const verdict = asObject(src?.verdict);
  if (
    src === null ||
    typeof src.label !== "string" ||
    verdict === null ||
    typeof verdict.ok !== "boolean" ||
    !Array.isArray(verdict.failures) ||
    verdict.ok !== (verdict.failures.length === 0)
  ) {
    return null;
  }
  return { label: src.label, inputs: src.inputs, failures: verdict.failures };
}

/** A junk entry, reported as the untested phase it stands in for. */
function junkPhase(entry, index) {
  const label = asObject(entry)?.label;
  const failure = {
    gate: "shape",
    tool: "railLengtheningRun",
    field: `graded[${index}]`,
    observed: entry,
    expected: GRADED_ENTRY,
  };
  return summarizePhase(
    typeof label === "string" ? label : `graded[${index}]`,
    asObject(entry)?.inputs,
    [failure],
  );
}

/**
 * Fold a live run's graded phases into one verdict per PRD §7 row per phase.
 *
 * Never throws, for any argument. A non-array is a run that graded nothing, and
 * so is an empty one: neither is ok.
 *
 * @param {unknown} graded  `[{label, inputs, verdict}]`, the driver's gradePhase
 *                          results under the labels it reports them by.
 * @returns {RailRunSummary}
 */
export function summarizeRailGateRun(graded) {
  if (!Array.isArray(graded)) return { ok: false, phases: [] };
  const phases = graded.map((entry, index) => {
    const read = readGradedEntry(entry);
    return read === null
      ? junkPhase(entry, index)
      : summarizePhase(read.label, read.inputs, read.failures);
  });
  const ok =
    phases.length > 0 && phases.every((phase) => Object.values(phase.rows).every((v) => v === PASS));
  return { ok, phases };
}

/** `v` for a string, otherwise its type — never a throw, whatever `v` is. */
function text(v) {
  return typeof v === "string" ? v : v === null ? "null" : Array.isArray(v) ? "array" : typeof v;
}

/**
 * Render a run summary as the lines a live run prints: one per phase naming each
 * row's verdict, each followed by that phase's failure records as
 * `formatFailures` words them — the gate module stays the one place a record
 * becomes English.
 *
 * Never throws, for any argument.
 *
 * @param {RailRunSummary} summary
 * @returns {string[]}
 */
export function formatRunSummary(summary) {
  const phases = asObject(summary)?.phases;
  if (!Array.isArray(phases) || phases.length === 0) {
    return ["no phase was graded, so no PRD row was tested"];
  }
  return phases.flatMap((entry) => {
    const phase = asObject(entry);
    if (phase === null) return [`malformed phase summary (${text(entry)})`];
    const rows = Object.entries(asObject(phase.rows) ?? {})
      .map(([row, verdict]) => `${row}=${text(verdict)}`)
      .join(" ");
    return [
      `phase '${text(phase.label)}': ${rows}`,
      ...formatFailures(phase.failures).map((line) => `    - ${line}`),
    ];
  });
}
