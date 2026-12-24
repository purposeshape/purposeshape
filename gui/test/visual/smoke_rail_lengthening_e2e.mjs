#!/usr/bin/env node
/**
 * e2e integration gate for task 5098: an AI agent lengthens printer_v01's Y
 * rails through `reify_set_parameter`, and the GUI keeps up.
 *
 * PRD docs/prds/v0_6/ai-native-editing.md §7 leaf ζ. Two edits, in order:
 *
 *   1. `CoreXY.y_rail_len`  800mm -> 1100mm — the rails overrun the frame, and
 *      the rail-span pin flips VIOLATED.
 *   2. `AFrame.rail_span_m` 800mm -> 1100mm — the frame catches up, the pin
 *      returns to SATISFIED, `AFrame.travel_avail` moves 510mm -> 810mm, and the
 *      ToolDock's pinned `yh_min_today` literal is knocked out of range, which
 *      is a SECOND expected flip rather than a defect.
 *
 * NOT A VISUAL-REGRESSION GATE, despite the directory: no screenshot is captured
 * and no baseline diffed (that is gui/test/visual/run.ts).
 *
 * EVERY PASS/FAIL DECISION LIVES IN `./railLengtheningGate.mjs`, never here.
 * This file is transport, I/O and sequencing: it opens the subject, reads
 * payloads and the subject's source, hands them to
 * `extractGateInputs`/`checkRailLengtheningGate`, and prints `formatFailures`.
 * That split is what gives the gate a CI signal at all —
 * `./railLengtheningGate.test.ts` exercises the whole decision function as pure
 * data, on every verify run, while this file can only ever run live.
 *
 * IT DRIVES A COPY, NOT THE TRACKED FILE. `reify_set_parameter` rewrites the
 * `.ri` SOURCE ON DISK, which is the point of the B2 assertion — so the subject
 * genuinely changes, and this file reads that copy's source straight off disk
 * (`readSubjectSource`). Owning the path is what makes that possible, and it
 * means NO PHASE RELOADS THE FILE to read it: the one disk WRITE inside a phase
 * is B2's `reify_save_file`, sequenced by `observeThenExtras`
 * (./railLengtheningGate.mjs), whose docblock says why the order matters.
 * Mutating the tracked design would leave a dirty tree on any crash, make the
 * gate non-idempotent, and put a half-restored engineering design one
 * interrupted run away. Instead the whole `prj/printer_v01/` directory
 * is copied to a `mkdtemp` dir and removed in a `finally`. Copying the DIRECTORY
 * (not just the one file) keeps `dev_capstan.ri` and `tools/` in place, and the
 * filename must stay `printer.ri` because the module path is filename-derived.
 *
 * LIVE-ONLY — NOT verify/CI-gated. Requires a running reify-gui launched with
 * REIFY_DEBUG=1 (real webview + OCCT).
 *
 * Usage:
 *   REIFY_DEBUG_PORT=<port> node gui/test/visual/smoke_rail_lengthening_e2e.mjs
 * or, self-launching:
 *   npm --prefix gui run test:smoke:rail-lengthening
 *
 * Every phase is graded, whatever an earlier one found, and the run ends with a
 * verdict per PRD §7 row per phase (pass | fail | untested), folded by
 * `summarizeRailGateRun` (./railLengtheningRun.mjs). A phase whose reading
 * could not be used stops the run after the rows graded so far are printed,
 * wherever the read was, observation or extras: a read that threw
 * (requireLiveRead, an extraction failure, open/idle readiness, or an
 * undiagnosed transport or fs error), or a verdict carrying a never-tested
 * record (say an in-band outage on the extras' engine_state or on
 * reify_save_file). See recordPhase.
 *
 * Exit 0 when every row of every phase passed; 1 when a row was violated, or
 * the driver diagnosed why a phase could not be graded (AssertedFailure); 2 on
 * a throw it did not diagnose (a dropped transport, an fs error, a bug).
 */

import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  PRINTER_RELPATH,
  RAIL_SPAN_CELL,
  SUBJECT_BASENAME,
  SUBJECT_SOURCE_ON_DISK,
  X_RAIL_LEN_CELL,
  Y_RAIL_LEN_CELL,
  checkRailLengtheningGate,
  extractGateInputs,
  formatFailures,
  observeThenExtras,
} from './railLengtheningGate.mjs';
import { formatRunSummary, summarizeRailGateRun, untestedReadings } from './railLengtheningRun.mjs';
import { makeDebugRpc } from './rpcEnvelope.mjs';
import { debugUrlForPort, resolveDebugPort, waitForServer } from './debugServerEndpoint.mjs';
import { describeRpcFailure, openFileWithRetry } from './smokeDriverGuards.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..');
/** The tracked original. Never opened, never written — only copied from. */
const SUBJECT_DIR = path.dirname(path.join(REPO_ROOT, PRINTER_RELPATH));

/**
 * How long to let the engine settle after an open or an edit.
 *
 * printer_v01 is a whole machine, not a fixture: reading `engine_state` while it
 * is still tessellating yields a partially-populated snapshot, which the gate's
 * non-vacuity floor would report as a failed load. That would be a READINESS
 * TIMEOUT charged to the wrong subsystem.
 */
const IDLE_TIMEOUT_MS = 120_000;

/**
 * The FS watcher's debounce window, and how far past it to wait.
 *
 * `reify_set_parameter` writes disk, so the watcher fires on the AI's own edit.
 * B5 is that the resulting reload changes nothing — but only a read taken AFTER
 * the window has elapsed can tell "idempotent" from "hasn't happened yet", and a
 * read taken exactly at the boundary would make the gate flaky in the direction
 * that PASSES. The margin buys the difference.
 */
const WATCHER_DEBOUNCE_MS = 100;
const WATCHER_DEBOUNCE_MARGIN = 10;

const PORT = resolveDebugPort(process.env);
const DEBUG_URL = debugUrlForPort(PORT);

// TWO FAILURE DIALECTS, one normalised shape — the fold that unifies them and
// the `tools/call` request shape both live in ./rpcEnvelope.mjs (CI-covered by
// rpcEnvelope.test.ts) rather than inline here, because this file can never run
// in CI. A top-level envelope error is a TRANSPORT failure and still throws, so
// waitForServer's catch keeps polling.
const rpc = makeDebugRpc(DEBUG_URL);

// ─── Helpers ─────────────────────────────────────────────────────────────────

let stepNum = 0;
function log(msg) {
  stepNum++;
  console.log(`[step ${stepNum}] ${msg}`);
}
/**
 * An ASSERTED failure — one the driver diagnosed: a phase it could not grade, or
 * a run whose rows did not all pass — as opposed to a throw it did not diagnose.
 * `main().catch` tells them apart and exits 1 vs 2.
 *
 * It is a THROW, not a `process.exit(1)`, and that is load-bearing rather than
 * stylistic: `process.exit` terminates synchronously and runs no pending
 * `finally`, so exiting here would skip `main`'s cleanup and leak a full
 * `mkdtemp` copy of `prj/printer_v01/` on every failing run — precisely the runs
 * this file's header promises to clean up after. `fail` is reachable from every
 * asserted failure (openFileWithRetry, waitForIdle, requireLiveRead, the
 * extraction branch, recordPhase, the end-of-run verdict), so that was every
 * failing run.
 */
class AssertedFailure extends Error {}

function fail(msg) {
  throw new AssertedFailure(msg);
}
function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

/**
 * Wait for the engine to stop evaluating, and ASSERT the verdict.
 *
 * `wait_for_idle` answers `{ok: true, idle_after_ms}` or an in-band
 * `{error: 'timeout' | 'engine_phase' | 'engine_not_started'}`. Logging it
 * without asserting is how a mid-flight read becomes a "the model failed to
 * load" verdict — see IDLE_TIMEOUT_MS.
 */
async function waitForIdle(what) {
  const result = await rpc('wait_for_idle', { timeout_ms: IDLE_TIMEOUT_MS });
  console.log(`  wait_for_idle (${what}):`, JSON.stringify(result));
  if (!result || result.ok !== true) {
    fail(
      `wait_for_idle did not reach idle within ${IDLE_TIMEOUT_MS}ms after ${what}: ` +
        `${JSON.stringify(result)}. This is a READINESS TIMEOUT, not a gate violation — the ` +
        `engine was still evaluating, so every reading below would have been taken mid-flight. ` +
        `Retry, or raise IDLE_TIMEOUT_MS, before suspecting a value-flow regression.`,
    );
  }
}

/**
 * Copy the tracked `prj/printer_v01/` into a fresh temp directory and return the
 * absolute path of the COPY's `printer.ri`.
 *
 * The caller removes the directory in a `finally`; see this file's header for
 * why the tracked design is never the subject. A copy that FAILS half way
 * (EACCES, ENOSPC) is reclaimed here instead, because at that point the caller
 * has no handle to reclaim it with.
 */
function copySubject() {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'reify-rail-lengthening-'));
  try {
    fs.cpSync(SUBJECT_DIR, path.join(work, path.basename(SUBJECT_DIR)), { recursive: true });
  } catch (err) {
    fs.rmSync(work, { recursive: true, force: true });
    throw err;
  }
  return { work, subject: path.join(work, path.basename(SUBJECT_DIR), SUBJECT_BASENAME) };
}

/**
 * The subject's `.ri` text as it is ON DISK right now.
 *
 * A plain file read of the copy this driver owns, and deliberately not an engine
 * tool: B2 and B7 are claims about what is on disk, and a tool that re-opens the
 * file (`reify_open_file`) is a full engine reload — which would turn every
 * phase that reads the source into a reload test (see observePhase).
 */
function readSubjectSource(subject) {
  return fs.readFileSync(subject, 'utf8');
}

/** What took the reading a failure record names: this driver's disk read, or a debug-MCP tool. */
function readKind(tool) {
  return tool === SUBJECT_SOURCE_ON_DISK ? 'disk read' : `debug-MCP read (${tool})`;
}

/**
 * Abort on a failed READ, naming it as the outage it is.
 *
 * A tool that failed means the phase was never TESTED; reporting it as a gate
 * violation is the most expensive misattribution this driver can produce. `null`
 * — the healthy answer from `describeRpcFailure` — passes straight through.
 */
function requireLiveRead(phase, diagnosis) {
  if (diagnosis === null || diagnosis === undefined) return;
  fail(
    `${diagnosis}\n  Phase '${phase}' was NEVER TESTED: this is a debug-MCP tool outage ` +
      `(docs/debug-mcp-contract.md §2a), not a value-flow or constraint-sync violation.`,
  );
}

/**
 * Read one observation of the live state, as the gate inputs for `phase`;
 * `gradePhase` grades it.
 *
 * NOTHING HERE RELOADS THE FILE. The three tool reads observe state the engine
 * already held, and the source comes straight off disk, which is what makes
 * "the geometry followed the edit WITHOUT a reload" an assertion rather than a
 * tautology. Reading the source through a tool that re-opens the file would
 * silently turn every phase into a reload test.
 *
 * That holds ACROSS the phase, not just inside this function: B2's
 * `reify_save_file` writes disk and the FS watcher reloads on it. So
 * `gradePhase` routes through `observeThenExtras` (./railLengtheningGate.mjs) —
 * whose docblock derives why — rather than taking an object: a phase's extras
 * are gathered only once this returns. Its source-level twin is
 * `awaited-extras-literal` (./smokeDriverConventions.ts).
 *
 * @returns {Promise<import('./railLengtheningGate.mjs').RailGateInputs>}
 */
async function observePhase(phase, subject) {
  const engineState = await rpc('engine_state');
  const storeAfterOpen = await rpc('store_state');
  const demandDispatch = await rpc('demand_dispatch');
  const source = readSubjectSource(subject);

  // Diagnose each read BEFORE anything optional-chains into it: an in-band
  // `{error: '<msg>'}` envelope is TRUTHY, so `storeAfterOpen?.editor?.activeFile`
  // sails past an outage to `undefined` and the run blames the frontend for what
  // was a tool failure (./smokeDriverGuards.mjs). Spelled out one call per
  // payload rather than looped, so each diagnosis names its own tool and the
  // `describeRpcFailure` / `storeAfterOpen` pairing ./smokeDriverConventions.ts
  // checks for is visible where a reader — and its regex — expects it. That
  // pairing is deliberately NOT spelled as a call here: the convention matches
  // the RAW source, comments included, so writing it out would satisfy the
  // check from a comment and leave the real diagnosis below unguarded.
  requireLiveRead(phase, describeRpcFailure(engineState, 'engine_state'));
  requireLiveRead(phase, describeRpcFailure(storeAfterOpen, 'store_state (post-open)'));
  requireLiveRead(phase, describeRpcFailure(demandDispatch, 'demand_dispatch'));
  console.log(`  active file: ${JSON.stringify(storeAfterOpen?.editor?.activeFile)}`);

  const { inputs, failures: extractionFailures } = extractGateInputs({
    phase,
    engineState,
    storeState: storeAfterOpen,
    source,
    demandDispatch,
  });

  // A failed READ is not a failed INVARIANT. Extraction names the outage and
  // leaves the field undefined; grading that would append a second, misleading
  // message under a headline blaming the AI write path. The headline names
  // each failing read by what took it, so a disk read is never called a tool's.
  if (extractionFailures.length > 0) {
    const outages = extractionFailures.filter((f) => f.gate === 'outage').map((f) => f.tool);
    const reads = [...new Set(extractionFailures.map((f) => readKind(f.tool)))];
    const kind = outages.length > 0 ? `debug-MCP tool outage (${outages.join(', ')})` : reads.join(', ');
    fail(
      `${kind} — phase '${phase}' NOT evaluated:\n  - ` +
        `${formatFailures(extractionFailures).join('\n  - ')}\n` +
        `The invariant was never tested. Restore the failing read, then re-run.`,
    );
  }

  return inputs;
}

/**
 * Observe the live state and grade it, folding in whatever extra PRD rows this
 * phase exercises.
 *
 * `gatherExtras` is a THUNK, not an object, and the sequencing lives in
 * `observeThenExtras` (./railLengtheningGate.mjs) rather than here — its
 * docblock is where the read-order rule and its consequence for PRD §7 B1 are
 * derived. See also observePhase's NOTHING HERE RELOADS THE FILE paragraph
 * above, and ./smokeDriverConventions.ts's `awaited-extras-literal`, which is
 * what stops the literal spelling coming back.
 *
 * The extras are merged into the inputs rather than checked separately so the
 * verdict stays ONE `{ok, failures}` — the driver has a single decision seam and
 * a single place where a record becomes English, which is the whole point of
 * keeping the decision in ./railLengtheningGate.mjs.
 *
 * A read that fails inside the phase, in the observation or its extras, rejects
 * with its own error, because observeThenExtras passes a thunk's failure through
 * unchanged, so requireLiveRead's outage message reaches main's catch as itself.
 */
async function gradePhase(phase, subject, gatherExtras) {
  const inputs = await observeThenExtras(() => observePhase(phase, subject), gatherExtras);
  return { inputs, verdict: checkRailLengtheningGate(inputs) };
}

/**
 * Issue one AI parameter write, returning the RAW envelope.
 *
 * Deliberately undiagnosed: half this gate's calls EXPECT an in-band error (B7),
 * so routing them through `requireLiveRead` would abort the run on the very
 * outcome being asserted. The success calls are checked by their phase verdict
 * instead — if a write silently failed, every cell reads its old value and the
 * value gate says so with the number it actually found.
 */
async function setParameter(cellId, value) {
  const envelope = await rpc('reify_set_parameter', { cell_id: cellId, value });
  console.log(`  reify_set_parameter(${cellId}, ${value}) -> ${JSON.stringify(envelope)}`);
  return envelope;
}

/**
 * The B2 reading: each expected cell's `cell_declaration`, plus the save that
 * must not change the file.
 *
 * The declarations are read BEFORE `reify_save_file`, and the save sits BETWEEN
 * the two disk reads: a byte-identical save proves the buffer the literals came
 * from equals disk (PRD ai-native-editing.md §7.1 B2). Payloads are passed raw,
 * like `saveFile`, because the gate classifies an in-band error as an outage.
 */
async function readSourceCanonical(subject, expected) {
  const source = readSubjectSource(subject);
  const declarations = {};
  for (const cell of Object.keys(expected)) {
    declarations[cell] = await rpc('cell_declaration', { cell_id: cell });
    console.log(`  cell_declaration(${cell}) -> ${JSON.stringify(declarations[cell])}`);
  }
  const saveFile = await rpc('reify_save_file', { file_path: subject });
  console.log(`  reify_save_file -> ${JSON.stringify(saveFile)}`);
  const sourceAfterSave = readSubjectSource(subject);
  return { source, expected, declarations, saveFile, sourceAfterSave };
}

/**
 * The B7 reading: a write that must be REFUSED, with the source either side.
 *
 * The source is read straight off disk before and after, so "no partial
 * mutation" is asserted against what is actually on disk rather than against
 * what the engine says it holds.
 */
async function attemptRefusedWrite(subject, cellId, value) {
  const sourceBefore = readSubjectSource(subject);
  const envelope = await setParameter(cellId, value);
  const sourceAfter = readSubjectSource(subject);
  return { tool: `reify_set_parameter(${cellId}, ${value})`, error: envelope, sourceBefore, sourceAfter };
}

/**
 * Append one graded phase to `run` under the label the summary reports it by,
 * and say how it went.
 *
 * A VIOLATION IS RECORDED AND THE RUN CONTINUES. A violated phase is a
 * well-formed reading of a live engine, so the next edit's phases still mean
 * what they claim; on printer_v01 the B1 freshness gate reds every phase read
 * in GUI steady state (#6470; docs/debug-mcp-recipe.md), and stopping on it
 * would leave every later PRD row ungraded.
 *
 * A READING THAT COULD NOT BE USED STOPS THE RUN, because the engine's state is
 * then unknown. Which records say so is decided by `untestedReadings`
 * (./railLengtheningRun.mjs), the same classification `summarizeRailGateRun`
 * uses to mark a phase's rows `untested`, so the table and the stop cannot
 * disagree. The phase is appended first, so the STOPPED EARLY table shows it.
 */
function recordPhase(run, label, graded) {
  run.push({ label, ...graded });
  const unusable = untestedReadings(graded.verdict.failures);
  if (unusable.length > 0) {
    fail(
      `phase '${label}' was NEVER TESTED — its reading could not be used:\n  - ` +
        `${formatFailures(unusable).join('\n  - ')}\n` +
        `The engine's state is now unknown, so no later phase would mean what it claims.`,
    );
  }
  if (graded.verdict.ok) {
    console.log(`  OK: phase '${label}' holds`);
    return;
  }
  console.log(
    `  RED: phase '${label}' violated:\n  - ${formatFailures(graded.verdict.failures).join('\n  - ')}`,
  );
}

/** Print the per-row table for `run` under `heading`, returning the summary it rendered. */
function reportRun(heading, run) {
  const summary = summarizeRailGateRun(run);
  console.log(`\n=== ${heading}: verdict per PRD §7 row (pass | fail | untested) ===`);
  for (const line of formatRunSummary(summary)) console.log(line);
  return summary;
}

// ─── Main ────────────────────────────────────────────────────────────────────

async function main() {
  console.log(`smoke_rail_lengthening_e2e: targeting debug server at ${DEBUG_URL}`);

  log('Waiting for debug server…');
  await waitForServer(rpc, PORT, { fail });
  console.log('  OK: server ready');

  const { work, subject } = copySubject();
  console.log(`  driving a COPY: ${subject}`);
  /** Every graded phase, in order — see recordPhase. */
  const run = [];
  try {
    // The retry budget, the `.ok` verdict and the failure wording live in
    // ./smokeDriverGuards.mjs, where vitest can cover them; a direct
    // rpc('open_file', …) here would re-implement all three and is a hard
    // violation of ./smokeDriverConventions.ts.
    log(`Opening the copy via open_file (with retry for WebView init)…`);
    const opened = await openFileWithRetry(rpc, subject, { fail });
    // `.includes`, not equality: `open_path_into_engine` canonicalizes, which
    // resolves /tmp's symlink, so the path that comes back is not the one that
    // went in.
    if (!String(opened?.path ?? '').includes(SUBJECT_BASENAME)) {
      fail(`open_file returned a path that is not the subject: ${JSON.stringify(opened)}`);
    }

    log('Waiting for the engine to finish realizing printer_v01…');
    await waitForIdle('open');

    // A THUNK, never an object literal — here and at every gradePhase call
    // below; see gradePhase's docblock above.
    log('Grading the baseline…');
    const baseline = await gradePhase('baseline', subject, async () => ({
      requires: ['fieldCoverage'],
      fieldCoverage: await rpc('engine_state'),
    }));
    recordPhase(run, 'baseline', baseline);

    // ── Edit 1: the rails overrun the frame ─────────────────────────────────
    log(`Setting ${Y_RAIL_LEN_CELL} to 1100mm via reify_set_parameter…`);
    await setParameter(Y_RAIL_LEN_CELL, '1100mm');
    await waitForIdle('the y_rail_len edit');

    // B1 lives in what observePhase does NOT do, not in a predicate: it reads
    // the source off disk, so the lengthened geometry and the moved cell are
    // observed on state the engine already held. Nothing reloaded the file to
    // produce them; observeThenExtras keeps B2's save out of the way.
    // READ-ONLY EXTRAS FIRST, and B2 LAST — the ordering this phase is built
    // around. readSourceCanonical WRITES DISK (reify_save_file), and watcher.rs
    // is a pure path/time trailing-edge debouncer (DEBOUNCE_DURATION = 100ms,
    // :17) with NO content hashing, so even a byte-identical save fires a
    // reload. Interposed between B5's two readings it would make B5 measure
    // churn from the SAVE as well as from the AI write — a second cause under
    // one verdict. So: grade B1/B3 and the pin flip on reads alone, settle B5,
    // and only then touch disk for B2.
    log('Grading after-y-rail (B1 live sync, B3 coverage, the pin flip)…');
    const afterYRail = await gradePhase('after-y-rail', subject, async () => ({
      requires: ['fieldCoverage'],
      fieldCoverage: await rpc('engine_state'),
    }));
    recordPhase(run, 'after-y-rail', afterYRail);

    // ── B5: the FS watcher re-fires on the write, and must change nothing ────
    log(`Waiting past the ${WATCHER_DEBOUNCE_MS}ms watcher debounce, then re-reading…`);
    await sleep(WATCHER_DEBOUNCE_MS * WATCHER_DEBOUNCE_MARGIN);
    await waitForIdle('the watcher re-read');
    const reReadInputs = await observePhase('after-y-rail', subject);
    const settled = await gradePhase('after-y-rail', subject, async () => ({
      requires: ['idempotentReload'],
      idempotentReload: { before: afterYRail.inputs, after: reReadInputs },
    }));
    recordPhase(run, 'after-y-rail (post-debounce)', settled);

    // ── B2: the edit landed in the SOURCE, and saving it changes nothing ─────
    log('Grading after-y-rail B2 (the literal is on disk, and the save is a no-op)…');
    const onDisk = await gradePhase('after-y-rail', subject, async () => ({
      requires: ['sourceCanonical'],
      sourceCanonical: await readSourceCanonical(subject, {
        [Y_RAIL_LEN_CELL]: '1100mm',
      }),
    }));
    recordPhase(run, 'after-y-rail (B2 on disk)', onDisk);

    // ── Edit 2: the frame catches up ────────────────────────────────────────
    log(`Setting ${RAIL_SPAN_CELL} to 1100mm via reify_set_parameter…`);
    await setParameter(RAIL_SPAN_CELL, '1100mm');
    await waitForIdle('the rail_span_m edit');

    // The rail-span pin returns to Satisfied, travel_avail reads 810mm, and the
    // ToolDock pin goes Violated — a REQUIRED cascade, not a tolerated one. See
    // RAIL_GATE_PHASES: this phase's expectations encode all three.
    // No settle step follows this phase, so B2's disk write has no B5 reading to
    // sit between and the thunk alone suffices — but the same ordering holds:
    // inside the thunk these reads still come after observePhase's.
    log('Grading after-rail-span (the pin recovers, travel_avail 810, ToolDock cascades)…');
    const afterRailSpan = await gradePhase('after-rail-span', subject, async () => ({
      requires: ['sourceCanonical', 'fieldCoverage'],
      sourceCanonical: await readSourceCanonical(subject, {
        [Y_RAIL_LEN_CELL]: '1100mm',
        [RAIL_SPAN_CELL]: '1100mm',
      }),
      fieldCoverage: await rpc('engine_state'),
    }));
    recordPhase(run, 'after-rail-span', afterRailSpan);

    // ── B7: two refusals, neither of which may touch disk ───────────────────
    // Two DIFFERENT reasons on purpose. x_rail_len is a derived `let` with no
    // default literal for `resolve_param_default_span` to return a span for, so
    // it is refused before any value is parsed; '45deg' is a well-formed literal
    // of the WRONG DIMENSION on a Length cell, so it is refused after. A gate
    // that only ever exercised one would not notice the other path losing its
    // atomicity.
    log('Attempting two writes that must be REFUSED, leaving disk byte-identical…');
    // The two attempts stay OUTSIDE the thunk, deliberately. They are the only
    // extras in this file that WRITE rather than read, and the phase observation
    // must post-date them: a refusal that corrupted the engine shows up in the
    // cells and pins graded below, which it could not if the observation were
    // taken first, and the run table charges it to B7 as well as B1
    // (`observedAfter` on EXTRA_GATES, ./railLengtheningGate.mjs). The thunk
    // then carries pure data, so nothing is hoisted.
    const rejections = [
      await attemptRefusedWrite(subject, X_RAIL_LEN_CELL, '900mm'),
      await attemptRefusedWrite(subject, RAIL_SPAN_CELL, '45deg'),
    ];
    const refused = await gradePhase('after-rail-span', subject, async () => ({
      requires: ['rejectionAtomicity'],
      rejectionAtomicity: rejections,
    }));
    recordPhase(run, 'after-rail-span (B7 rejections)', refused);
  } catch (err) {
    // The rows graded before the run stopped are still the record of this run.
    reportRun('STOPPED EARLY', run);
    throw err;
  } finally {
    // Removed whatever happened above, so a crashed run leaves no half-edited
    // copy of an engineering design behind and the next run starts clean.
    fs.rmSync(work, { recursive: true, force: true });
  }

  if (!reportRun('rail-lengthening run', run).ok) {
    fail('not every PRD row of every phase passed — see the table above');
  }
  console.log('\n=== SMOKE PASS: smoke_rail_lengthening_e2e ===');
  process.exit(0);
}

main().catch((err) => {
  // The two exit codes the house convention distinguishes: 1 = a row was
  // violated, or the driver diagnosed why a phase could not be graded; 2 = a
  // throw it did not diagnose (a dropped transport, an fs error, a bug). Routing
  // `fail` through the same unwind as a real throw is what keeps `main`'s
  // `finally` on the path for both.
  if (err instanceof AssertedFailure) {
    console.error(`\nFAIL: ${err.message}`);
    process.exit(1);
  }
  console.error('\nUnexpected error:', err);
  process.exit(2);
});
