use std::collections::HashMap;

use reify_compiler::cfg::CfgSet;
use reify_core::{ConstraintNodeId, ContentHash, Diagnostic, DiagnosticCode, VersionId};
use reify_ir::{Freshness, Satisfaction};
use tower_lsp::lsp_types::{self, Url};

use crate::analysis::{Analysis, CompiledDocument, EngineMode};
use crate::convert;
use crate::document::DocumentState;

/// The `fea-not-evaluated` constraint hint the pipeline appends to its diagnostics.
mod fea_hint;

/// The eval/check-pass containment guard: the LSP's reporting of
/// [`reify_eval::first_unrepresentable_cell`]'s eval-readiness answer.
pub(crate) mod eval_guard;

/// Persistent evaluation state maintained across edits.
///
/// Holds the incremental Engine and the last evaluated document's eval-cache
/// key, so the server can incrementally update diagnostics when the source
/// changes. It compiles nothing: every document's compile is its
/// [`DocumentState::analysis`], under the cfg the document was stamped with.
/// The eval-cache key does not cover that cfg, so the server starts a fresh
/// `EvalState` whenever the session cfg changes. It resets it under the
/// same write lock that re-stamps the documents, and a diagnostics pass takes
/// its document and this state under one write lock (`LockedEvalState` in
/// `crate::server`), so no pass pairs a document with an `EvalState` warmed
/// under another cfg.
pub struct EvalState {
    engine: reify_eval::Engine,
    version_counter: u64,
    /// The last evaluated document's eval-cache key.
    last_eval_cache_key: Option<ContentHash>,
}

impl EvalState {
    /// Create a new evaluation state over an untraced engine from
    /// [`crate::analysis::new_engine`]: the real `SimpleConstraintChecker` at
    /// eval time, no geometry kernel, no compute trampoline.
    ///
    /// The **EVAL-time** checker is independent of the **COMPILE-time**
    /// checker `crate::analysis::analyse` injects into the document compile
    /// (task #6798, PRD leaf pi): one feeds constraint-satisfaction evaluation
    /// after eval, the other feeds `auto:` candidate feasibility during
    /// compile.
    pub fn new() -> Self {
        Self {
            engine: crate::analysis::new_engine(EngineMode::Untraced),
            version_counter: 0,
            last_eval_cache_key: None,
        }
    }

    /// The last evaluated document's eval-cache key, if any: its module's
    /// content hash, combined with every imported module's source for a
    /// document compiled as a program.
    pub fn last_content_hash(&self) -> Option<ContentHash> {
        self.last_eval_cache_key
    }

    /// Returns true if the engine has been initialized by a prior `eval()` or `eval_cached()` call.
    pub fn is_engine_initialized(&self) -> bool {
        self.engine.is_initialized()
    }
}

impl Default for EvalState {
    fn default() -> Self {
        Self::new()
    }
}

/// One server log line, addressed to the client rather than to a stream.
///
/// A struct rather than a `(MessageType, String)` pair or a pre-formatted
/// string so the severity stays a typed field the transport can map onto
/// `window/logMessage`'s `type`, and so a reader at a call site sees which
/// is which without counting tuple positions.
///
/// Owned, not borrowed: `crate::server::NotificationSink` is object-safe and
/// its `ClientSink` implementation moves the line into a spawned task, so
/// there is no caller frame for a borrow to outlive.
///
/// Lives with its producer rather than with its transport, and is
/// re-exported by `crate::server` for the latter: a value whose two fields
/// are a severity and a string is transport-neutral, and defining it there
/// made this module — which claims on [`DiagnosticsResult::log_messages`]
/// to know nothing about the transport — name that module anyway.
pub struct LogLine {
    pub typ: lsp_types::MessageType,
    pub message: String,
}

/// Result from the stateful diagnostics pipeline.
pub struct DiagnosticsResult {
    /// LSP diagnostics to publish.
    pub diagnostics: Vec<lsp_types::Diagnostic>,
    /// Exported geometry data (if geometry kernel is configured).
    pub geometry_output: Option<Vec<u8>>,
    /// Server log lines the pipeline produced, for the caller to route.
    ///
    /// RETURNED rather than written, so this stage stays a pure function of
    /// its inputs and knows nothing about the transport: threading a
    /// `NotificationSink` down here would make the pipeline depend on it and
    /// force every one of its in-crate test call sites to supply one, and
    /// stashing lines on [`EvalState`] would be a hidden side-channel
    /// through mutable shared state with an implicit drain point. Sitting
    /// beside `diagnostics` puts them where a reader already looks.
    ///
    /// Decisively: this leaves ONE module — `server.rs` — owning both the
    /// channel and the write-lock ordering invariant that governs when it
    /// may be used, so every log site in the server is forwarded from the
    /// same place, spelled the same way, for the same reason (task #6329).
    pub log_messages: Vec<LogLine>,
    /// None when parse errors or the analysis's eval-readiness verdict (`eval_guard::skip_reason`) stopped the pipeline.
    pub check_result: Option<reify_eval::CheckResult>,
}

impl DiagnosticsResult {
    /// The result of a pipeline that stopped before evaluating: no geometry,
    /// no log lines and no `CheckResult`, only the diagnostics collected so far.
    fn stopped(diagnostics: Vec<lsp_types::Diagnostic>) -> Self {
        Self {
            diagnostics,
            geometry_output: None,
            log_messages: Vec::new(),
            check_result: None,
        }
    }
}

/// Run the stateful pipeline over the text `source` of the document at `uri`,
/// compiled under the host-default cfg: [`compute_document_diagnostics`] over
/// a transient [`DocumentState`] holding that text.
///
/// The server never calls this. It diagnoses only the documents it holds,
/// through [`compute_document_diagnostics`] over the state its
/// `DocumentStore` holds, stamped with the session cfg: a held document's
/// stored state, shared with every provider so one version compiles once.
/// A didChange for a URI it does not hold is only logged, never diagnosed.
///
/// This is a host-default convenience for callers that hold no
/// `DocumentStore`: tests, and reify-cli's parity harness. A caller that
/// reuses one [`EvalState`] across calls must keep to one cfg, since the
/// eval-cache key does not cover it (see [`EvalState`]); this function always
/// compiles under the host default, so it keeps to one by construction.
pub fn compute_diagnostics_with_state(
    state: &mut EvalState,
    source: &str,
    uri: &Url,
) -> DiagnosticsResult {
    let document = DocumentState::new(uri.clone(), source.to_string(), 0, CfgSet::host_default());
    compute_document_diagnostics(state, &document)
}

/// Run the stateful parse → compile → eval → check pipeline over `document`.
///
/// Maintains a persistent Engine in EvalState across calls. On each call:
/// read the document's cached parse and its per-version analysis (the one
/// compile and eval-readiness verdict that hover and completion share), then
/// either incremental `eval_cached` (when the eval-cache key is unchanged) or
/// a fresh cold-start `eval` (when it changed), then `check_snapshot` for
/// constraint results, and convert to LSP diagnostics. Each of those steps is
/// a private stage function — `parse_stage`, `compile_stage`, `guard_stage`,
/// `eval_stage`, `check_stage`, then the stages that each return the
/// diagnostics they own — and this function is their sequence. Only the
/// evaluation runs on `state`'s warm engine.
///
/// ## Compile-time checker: real `SimpleConstraintChecker`, not a stub (task #6798)
///
/// `compile_stage` reads the document's [`Analysis`], compiled by
/// `crate::analysis::analyse` under strict stdlib visibility:
/// `program::compile_program` for a file-backed document and
/// `program::compile_detached_entry` for a document with no file, with the
/// real `SimpleConstraintChecker` both ways. That checker matches
/// `reify check`'s compile path (`parse_and_compile` /
/// `program::compile_program_with_parsed_entry` in
/// `crates/reify-cli/src/main.rs`) and the GUI (`compile_buffer` in
/// `gui/src-tauri/src/engine.rs`) instead of the compile-time
/// `CompileTimeIndeterminateChecker` stub. So
/// `auto:` candidate feasibility now sees the same constraint verdicts the
/// CLI does: the LSP no longer reports `E_AUTO_TYPE_PARAM_AMBIGUOUS` on a
/// constant constraint that the CLI resolves to
/// `E_AUTO_TYPE_PARAM_NO_CANDIDATE` (PRD
/// `docs/prds/v0_6/driver-contract-implementation.md` leaf pi / §5 BT8 / §12
/// premise correction 3). Cited by symbol rather than file:line, so the
/// pointers survive refactors.
///
/// This is a **compile-time change only**. The eval-time Engine built by
/// [`EvalState::new`] is untouched: still a bare
/// `Engine::new(SimpleConstraintChecker, None)` (`crate::analysis::new_engine`), with no
/// `register_compute_fns` / `register_compute_trampolines` call, so no
/// keystroke-time FEA/buckling/form-find solve ever runs — the Leo-ratified
/// subtraction described in the next section stands unchanged. Locked by one
/// executable contract, in `mod tests` (`diagnostics/tests.rs`):
/// `fea_bearing_constraint_produces_no_false_violation_or_false_pass`, which
/// also serves as the BT8-reverse lock for this compile-time change.
///
/// The checker swap is PAIRED with an eval-skip guard. Failing `auto:`
/// candidate feasibility at compile time is exactly what leaves an
/// unsubstituted `Type::TypeParam` value cell in the graph, which panics eval
/// in debug builds (root cause owned by task **#6851**; mechanism in
/// [`reify_eval::first_unrepresentable_cell`]'s doc). `analyse` asks that
/// predicate once per document version ([`Analysis::skipped`]); every
/// consumer of the analysis skips its eval/check pass on it, and this
/// function, after collecting the compile-stage diagnostics, reports which
/// cell forced the skip through `eval_guard::skip_reason` — to the server log,
/// and as an editor-visible Warning. The user still gets the `E_AUTO_TYPE_PARAM_*`
/// error this section is about where there is one, and the server stays
/// alive. The guard tests the graph for an unrepresentable cell,
/// NOT the diagnostics for an error: a compile error that leaves the graph
/// representable does not suppress eval, because the LSP evaluates through
/// non-fatal ones on purpose.
///
/// ## Engine posture: deliberately NO compute trampolines
///
/// `EvalState::new` builds a bare `Engine::new(SimpleConstraintChecker,
/// None)`, and this function never calls `register_compute_fns` /
/// `register_compute_trampolines` on it — no FEA/buckling/modal compute
/// trampoline is ever registered on the LSP's engine, so no keystroke-time
/// FEA/buckling/modal solve ever runs. This is the Leo-ratified posture for
/// the LSP (PRD `compute-fea-hardening.md`, INV-FEA-1 §2): keystroke-time
/// compute solves are rejected outright here, under any guard scheme — not
/// merely deferred.
///
/// Consequence: `@optimized("solver::elastic_static")` FEA-result
/// constraints (e.g. `constraint peak_stress < limit` over
/// `result.max_von_mises`) body-inline to `undef` and evaluate as
/// `Satisfaction::Indeterminate`. Because the two constraint-diagnostic
/// emitters, `check_diagnostics` and `violation_diagnostics` (both gated on
/// `entry.satisfaction == Satisfaction::Violated` — the `violated_messages`
/// skip-set construction and the span-aware ERROR emission) skip
/// `Indeterminate`, such a constraint surfaces **no violation diagnostic**
/// today — and, pending task C2's hint diagnostic, no diagnostic at all,
/// silently indistinguishable from "no constraint".
///
/// **Severity of the missing-trampoline diagnostic (task 5311):** the engine
/// surfaces its own "no registered compute trampoline (falling back to
/// body-inlining)" diagnostic for `@optimized` FEA solves at
/// `Severity::Warning`, carrying
/// `DiagnosticCode::NoRegisteredComputeTrampoline`.  The engine conditions that
/// severity on its compute registry being entirely EMPTY, and the LSP builds
/// `Engine::new(checker, None)` and never registers a trampoline, so it is
/// always on the Warning arm.  (`reify check` / `reify eval` / `reify build`
/// register the production bundle and so receive `Severity::Error`.)
///
/// That is ONLY about this fallback diagnostic.  It leaves the LSP's SEPARATE
/// `fea-not-evaluated` INFORMATION constraint hint (emitted by `fea_hint`)
/// entirely untouched, and INV-FEA-1 ratified — the two must not be conflated:
/// one reports that no trampoline was registered, the other that a constraint
/// was consequently not evaluated.
///
/// This trampoline-free posture is an executable contract locked by one
/// test, in `mod tests` (`diagnostics/tests.rs`):
/// `fea_bearing_constraint_produces_no_false_violation_or_false_pass` — also
/// the lock that task #6798's compile-time checker injection (see the section
/// above) does not disturb this posture, by observing that every
/// missing-trampoline diagnostic the engine reports is a Warning, which the
/// engine picks only when its compute registry is empty — changing this
/// posture requires updating that test intentionally.
pub fn compute_document_diagnostics(
    state: &mut EvalState,
    document: &DocumentState,
) -> DiagnosticsResult {
    let source = document.text.as_str();
    let uri = document.uri();
    // Early-return on parse errors: the partial AST fed to compile/eval produces
    // misleading secondary diagnostics. Match the behaviour of
    // Engine::load_from_source's early-return on parse errors. Checked on the
    // cached parse, before the analysis memo is touched.
    if let Err(parse_diagnostics) = parse_stage(document) {
        return DiagnosticsResult::stopped(parse_diagnostics);
    }
    let (analysis, mut diagnostics) = compile_stage(document);

    // Containment (task #6851): a FAILED `auto:` resolution leaves an
    // unsubstituted `Type::TypeParam` value cell that panics eval in debug
    // builds — see `reify_eval::first_unrepresentable_cell`'s doc comment for the
    // mechanism. The compile-stage diagnostics, which are the user-visible
    // signal task #6798 is about, are already collected by `compile_stage`
    // above, so the editor still reports NoCandidate/Ambiguous; we simply never
    // feed such a graph to the engine. Same containment idiom and same reasoning
    // as the parse-error early return above: a graph we know is malformed
    // produces misleading (here: fatal) secondary results.
    //
    // Placement before `eval_stage`, the first state mutation, is LOAD-BEARING.
    // `state.version_counter` and `state.last_eval_cache_key` both stay
    // unadvanced, leaving `EvalState` exactly as it was, so the next keystroke
    // evaluates `content_unchanged` to false and takes the cold-start branch.
    // Advancing `last_eval_cache_key` here would create precisely the
    // stale-cache bug the `content_unchanged` comment in `eval_stage` warns
    // about: `eval_cached` returns empty diagnostics by construction, so a
    // module that was never evaluated would silently report none.
    if let Some(skip_warning) = guard_stage(&analysis) {
        diagnostics.push(skip_warning);
        return DiagnosticsResult::stopped(diagnostics);
    }

    let Evaluated {
        document,
        eval_diagnostics,
        mut log_messages,
    } = eval_stage(state, analysis.document());
    let Checked {
        check_result,
        eval_diagnostics,
        log_messages: check_log_messages,
    } = check_stage(&mut state.engine, document.module(), eval_diagnostics);
    log_messages.extend(check_log_messages);

    diagnostics.extend(check_diagnostics(&check_result, source, uri));
    diagnostics.extend(eval_time_diagnostics(&eval_diagnostics, source, uri));
    diagnostics.extend(violation_diagnostics(&check_result, &document, source));
    diagnostics.extend(fea_hint::fea_not_evaluated_hints(
        &state.engine,
        &document,
        &check_result,
        source,
    ));
    diagnostics.extend(freshness_diagnostics(
        &state.engine,
        &document,
        &check_result.values,
        source,
    ));

    // Record the eval-cache key so the next call can choose incremental vs cold-start.
    state.last_eval_cache_key = Some(document.eval_cache_key());

    DiagnosticsResult {
        diagnostics,
        geometry_output: None,
        log_messages,
        check_result: Some(check_result),
    }
}

/// The document's cached parse ([`DocumentState::parsed_module`], prelude-aware
/// so stdlib enum references like `CorrosionClass.C5` disambiguate to
/// `EnumAccess` rather than `MemberAccess`; see task 2525), checked for parse
/// errors.
///
/// `Err` carries the converted parse errors when there are any.
fn parse_stage(document: &DocumentState) -> Result<(), Vec<lsp_types::Diagnostic>> {
    let parsed = document.parsed_module();
    if parsed.errors.is_empty() {
        Ok(())
    } else {
        Err(parsed
            .errors
            .iter()
            .map(|err| convert::convert_parse_error(err, &document.text, document.uri()))
            .collect())
    }
}

/// The document's per-version [`Analysis`], compiled with the real checker
/// (task #6798, PRD leaf pi) — see [`compute_document_diagnostics`]'s
/// "## Compile-time checker" doc section for the full rationale — under the
/// cfg the document was stamped with, and its converted compile diagnostics.
fn compile_stage(
    document: &DocumentState,
) -> (std::sync::Arc<Analysis>, Vec<lsp_types::Diagnostic>) {
    let analysis = document.analysis();
    let diagnostics = analysis
        .compiled()
        .diagnostics
        .iter()
        .map(|diag| convert::convert_diagnostic(diag, &document.text, document.uri()))
        .collect();
    (analysis, diagnostics)
}

/// The editor-visible Warning for a document the eval guard skips, if any.
///
/// Observability: skipping eval silently costs the whole document its
/// eval-time diagnostics and constraint results, so say so in the
/// editor as well as the server log. `skip_reason` has already written
/// the log line (throttled); the Warning is what a user sees on
/// the shapes that carry NO compile diagnostic of their own — see
/// `SkippedEval::diagnostic`.
fn guard_stage(analysis: &Analysis) -> Option<lsp_types::Diagnostic> {
    eval_guard::skip_reason(analysis).map(|skipped| skipped.diagnostic())
}

/// A compiled document after the engine evaluated it.
struct Evaluated {
    /// The document, loaded into the engine that evaluated it.
    document: CompiledDocument,
    /// Eval-time diagnostics captured from `eval()` / `eval_cached()`.
    eval_diagnostics: Vec<Diagnostic>,
    log_messages: Vec<LogLine>,
}

/// Evaluate `document` on `state`'s engine: incremental `eval_cached` when
/// structure is unchanged, else cold-start `eval`.
///
/// The one stage that advances `state.version_counter` and may replace
/// `state.engine`; [`check_stage`]'s full-check fallback also mutates that
/// engine. It leaves `state.last_eval_cache_key` for the caller to advance once
/// the later stages have run — see the final statement of
/// [`compute_document_diagnostics`].
fn eval_stage(state: &mut EvalState, document: &CompiledDocument) -> Evaluated {
    state.version_counter += 1;

    // Use the incremental eval_cached path only when content is unchanged AND
    // the engine has already been initialized by a prior eval(). An uninitialized
    // engine must always take the cold-start branch regardless of last_eval_cache_key:
    // eval_cached returns empty diagnostics by construction, so routing an
    // uninitialized engine through it would silently drop eval-time errors.
    let content_unchanged = state
        .last_eval_cache_key
        .map(|key| key == document.eval_cache_key())
        .unwrap_or(false)
        && state.is_engine_initialized();

    // Observability: if the key *did* match but the engine was uninitialized,
    // that is the specific invariant violation the engine-init guard (above) was
    // added to catch — last_eval_cache_key was set without a preceding eval().
    // Log a warning in debug builds so the decoupling is not silent. Not a
    // debug_assert!: the state is reachable, if only through a panic inside
    // eval after the engine replacement below followed by the server's Mutex
    // poison recovery, and the right response is to handle it correctly
    // (which we do below) and warn.
    let log_messages: Vec<LogLine> = Vec::new();
    #[cfg(debug_assertions)]
    let log_messages: Vec<LogLine> = if state.last_eval_cache_key == Some(document.eval_cache_key())
        && !state.is_engine_initialized()
    {
        vec![LogLine {
            typ: lsp_types::MessageType::WARNING,
            message: "[reify-lsp] WARNING: eval-cache key matched but engine was uninitialized \
                      — last_eval_cache_key was set without a preceding eval(); \
                      cold-start forced to prevent silent diagnostic loss (engine-init guard)"
                .to_string(),
        }]
    } else {
        log_messages
    };

    if !content_unchanged {
        state.engine = crate::analysis::new_engine(EngineMode::Untraced);
    }
    let document = document.loaded_into(&mut state.engine);
    let compiled = document.module();

    // Capture eval-time diagnostics from eval() / eval_cached().
    //
    // Both eval() and eval_cached() now emit the same diagnostic kinds:
    // circular let-binding dependencies, sub-component lookup failures,
    // param_override type/dimension mismatches, solver Infeasible / NoProgress.
    // These are NOT reflected in check_snapshot()'s CheckResult and would be
    // silently dropped without this capture. `check_stage` drops the captured
    // copy on its full-check fallback, where keeping it would double-emit them.
    let eval_diagnostics: Vec<Diagnostic> = if content_unchanged {
        state
            .engine
            .eval_cached(compiled, VersionId(state.version_counter))
            .eval_result
            .diagnostics
    } else {
        state.engine.eval(compiled).diagnostics
    };

    Evaluated {
        document,
        eval_diagnostics,
        log_messages,
    }
}

/// The constraint results of an evaluated document, with the eval-time
/// diagnostics that remain standing beside them.
struct Checked {
    check_result: reify_eval::CheckResult,
    /// The captured eval-time diagnostics, or none when the full-check
    /// fallback already carries them in `check_result`.
    eval_diagnostics: Vec<Diagnostic>,
    log_messages: Vec<LogLine>,
}

/// Check constraints from the engine's snapshot, falling back to full `check()`
/// if the snapshot is absent.
///
/// `check()` re-runs eval() internally and includes its diagnostics in
/// `CheckResult.diagnostics`, so on the fallback the independently captured
/// `eval_diagnostics` are dropped to avoid double-emission.
fn check_stage(
    engine: &mut reify_eval::Engine,
    compiled: &reify_compiler::CompiledModule,
    eval_diagnostics: Vec<Diagnostic>,
) -> Checked {
    match engine.check_snapshot(compiled) {
        Some(check_result) => Checked {
            check_result,
            eval_diagnostics,
            log_messages: Vec::new(),
        },
        None => {
            let log_line = LogLine {
                typ: lsp_types::MessageType::WARNING,
                message:
                    "[reify-lsp] check_snapshot returned None after eval, falling back to full check"
                        .to_string(),
            };
            Checked {
                check_result: engine.check(compiled),
                eval_diagnostics: Vec::new(),
                log_messages: vec![log_line],
            }
        }
    }
}

/// The check result's own diagnostics, minus the checker's constraint-violation
/// lines.
///
/// Skips constraint checker messages (formats: "constraint {id} violated" and, when
/// a label is present, "constraint {label} violated") since [`violation_diagnostics`]
/// generates span-aware versions.
///
/// When a constraint has a label (e.g. `forall@v[0]` from forall_elaborate.rs),
/// `engine_constraints::labeled_diagnostics` rewrites the message to replace the raw
/// ConstraintNodeId with the label — producing `"constraint forall@v[0] violated"`.
/// We must therefore include both the id-format AND the label-format in the filter set
/// to correctly skip those messages and avoid double-emission.
fn check_diagnostics(
    check_result: &reify_eval::CheckResult,
    source: &str,
    uri: &Url,
) -> Vec<lsp_types::Diagnostic> {
    let violated_messages: std::collections::HashSet<String> = check_result
        .constraint_results
        .iter()
        .filter(|e| e.satisfaction == Satisfaction::Violated)
        .flat_map(|e| {
            let id_msg = format!("constraint {} violated", e.id);
            let label_msg = e
                .label
                .as_deref()
                .map(|l| format!("constraint {} violated", l));
            std::iter::once(id_msg).chain(label_msg)
        })
        .collect();
    let mut diagnostics = Vec::new();
    for diag in &check_result.diagnostics {
        if !violated_messages.contains(&diag.message) {
            diagnostics.push(convert::convert_diagnostic(diag, source, uri));
        }
    }
    diagnostics
}

/// The eval-time diagnostics captured from `eval()` / `eval_cached()`, converted
/// for the editor — the merge stage.
///
/// The `eval_diagnostics_never_use_constraint_violation_format` and
/// `eval_diag_format_*` tests enforce the invariant that eval() never emits the
/// `constraint <entity>#constraint[<index>] violated` format, covering every known
/// eval-time emitter:
///
/// - circular let-binding (unfold.rs / engine_eval.rs)
/// - param_override type-kind / dimension mismatch (engine_eval.rs)
/// - sub-component lookup failure (engine_eval.rs)
/// - solver Infeasible / NoProgress (engine_eval.rs)
///
/// No *format*-based filter is applied here: if the invariant ever breaks, the
/// cluster fails loudly in CI and a maintainer must add a filter or update this
/// merge. Keeping a silent defensive filter would hide the very regression
/// the cluster is designed to detect.
///
/// Exactly one code-based exclusion applies (task 5240):
/// `DiagnosticCode::EvalCachedGuardedGroupsFallback`. Every diagnostic in the
/// list above reports a genuine USER fault. That one does not — it is an
/// internal engine note saying `eval_cached` delegated to the cold `eval()`
/// because the module carries `where`-guarded groups. The values returned are
/// the correct cold-eval ones, so nothing user-facing is wrong and nothing
/// belongs in the editor. Without this drop, every valid `.ri` file using
/// `where` — including the shipped stdlib
/// `crates/reify-compiler/stdlib/determinacy_purposes.ri` and
/// `examples/m5_guarded_enum.ri` — would show a spurious warning that
/// flickers in and out as the user types, appearing only on the keystrokes
/// that take the `content_unchanged` warm path of [`eval_stage`].
///
/// Matched by CODE, not by message substring, per this crate's
/// `fea_hint::FEA_NOT_EVALUATED_CODE` precedent: a copy-edit to the engine's
/// wording must never silently re-open the leak. Its presence on the engine
/// side is locked by
/// `crates/reify-eval/tests/harness_engine/eval_cached_guarded_groups.rs`.
fn eval_time_diagnostics(
    eval_diagnostics: &[Diagnostic],
    source: &str,
    uri: &Url,
) -> Vec<lsp_types::Diagnostic> {
    let mut diagnostics = Vec::new();
    for diag in eval_diagnostics {
        if diag.code == Some(DiagnosticCode::EvalCachedGuardedGroupsFallback) {
            continue;
        }
        diagnostics.push(convert::convert_diagnostic(diag, source, uri));
    }
    diagnostics
}

/// Explicit diagnostics for constraint violations with source spans.
///
/// Per-element forall provenance (PRD criterion 10,
/// docs/prds/forall-statement-form.md): when a constraint originates from a
/// `forall` statement, `forall_elaborate.rs` emits one `CompiledConstraint`
/// per element with `label = Some("forall@<var>[<idx>]")` (e.g. `forall@v[0]`).
/// That label propagates unchanged through
/// `ConstraintCheckEntry.label` and surfaces verbatim in the LSP diagnostic
/// message via [`constraint_violated_message`]'s `Some(label)` branch — the
/// resulting message is `"constraint violated: forall@v[<idx>]"`.  No parsing or
/// reformatting of the label is required; the index is the per-element provenance carrier.
/// Regression-lock: `forall_per_element_constraint_violation_surfaces_element_index`
/// (`diagnostics/tests.rs`) pins this contract end-to-end.
fn violation_diagnostics(
    check_result: &reify_eval::CheckResult,
    document: &CompiledDocument,
    source: &str,
) -> Vec<lsp_types::Diagnostic> {
    let constraint_ranges: HashMap<ConstraintNodeId, lsp_types::Range> = document
        .module()
        .templates
        .iter()
        .enumerate()
        .flat_map(|(index, t)| t.constraints.iter().map(move |c| (index, c)))
        .map(|(index, c)| {
            (
                c.id.clone(),
                document.template_span_range(source, index, c.span),
            )
        })
        .collect();

    let mut diagnostics = Vec::new();
    for entry in &check_result.constraint_results {
        if entry.satisfaction == Satisfaction::Violated {
            let msg = constraint_violated_message(entry);
            let range = constraint_ranges
                .get(&entry.id)
                .copied()
                .unwrap_or_default();
            diagnostics.push(lsp_types::Diagnostic {
                range,
                severity: Some(lsp_types::DiagnosticSeverity::ERROR),
                source: Some("reify".to_string()),
                message: msg,
                ..Default::default()
            });
        }
    }
    diagnostics
}

/// Freshness diagnostics for Pending and Failed cells (arch §7.1, §9.2).
///
/// Final → no emission (success state, no diagnostic by definition).
/// Intermediate → no emission (transient progress; arch §7.2 "naturally quiets";
///   not actionable in an editor — LSP diagnostics are for states users can act on).
/// Pending → WARNING with code "computation-pending" (upstream dependency failed).
///   The message includes the chain-root cell name when known, e.g.
///   "computation pending: upstream dependency failed (because Bracket.volume failed)".
///   Falls back to the static string when pending_cause is None (bulk mark_pending
///   paths that intentionally omit a cause; see cache.rs:482-513).
/// Failed → ERROR with code "computation-failed" (this cell's computation broke).
///
/// A `where`/`else` member is walked while `guard_values` selects its arm.
///
/// Constraint violations are intentionally NOT emitted here — they route through
/// `Satisfaction::Violated` (arch §9.3), not `Freshness::Failed`. The separation
/// regression test `constraint_violation_does_not_produce_computation_failed` pins this.
fn freshness_diagnostics(
    engine: &reify_eval::Engine,
    document: &CompiledDocument,
    guard_values: &reify_ir::ValueMap,
    source: &str,
) -> Vec<lsp_types::Diagnostic> {
    // Iterate the compiled templates Vec directly (not a HashMap) so diagnostic
    // ordering is deterministic — same compile-defined cell order on every call.
    // Using a HashMap would yield entries in unstable order, causing flapping in
    // snapshot tests and non-deterministic output for the user.
    let mut diagnostics = Vec::new();
    for (template_index, template) in document.module().templates.iter().enumerate() {
        for vc in template.active_value_cells(guard_values) {
            match engine.freshness(&reify_eval::cache::NodeId::Value(vc.id.clone())) {
                Freshness::Failed { error } => {
                    let range = document.template_span_range(source, template_index, vc.span);
                    diagnostics.push(lsp_types::Diagnostic {
                        range,
                        severity: Some(lsp_types::DiagnosticSeverity::ERROR),
                        code: Some(lsp_types::NumberOrString::String(
                            "computation-failed".to_string(),
                        )),
                        source: Some("reify".to_string()),
                        message: format!("computation failed: {}", error.message()),
                        ..Default::default()
                    });
                }
                Freshness::Pending { .. } => {
                    let range = document.template_span_range(source, template_index, vc.span);
                    // O(1) HashMap lookup on NodeCache::pending_cause. When the
                    // cause is present we embed it in the message so the user sees
                    // which upstream cell failed. Falls back to the historic static
                    // string when None (bulk mark_pending path, cache.rs:482-513).
                    let cause =
                        engine.pending_cause(&reify_eval::cache::NodeId::Value(vc.id.clone()));
                    let message = match cause {
                        Some(node) => format!(
                            "computation pending: upstream dependency failed (because {} failed)",
                            node
                        ),
                        None => "computation pending: upstream dependency failed".to_string(),
                    };
                    diagnostics.push(lsp_types::Diagnostic {
                        range,
                        severity: Some(lsp_types::DiagnosticSeverity::WARNING),
                        code: Some(lsp_types::NumberOrString::String(
                            "computation-pending".to_string(),
                        )),
                        source: Some("reify".to_string()),
                        message,
                        ..Default::default()
                    });
                }
                Freshness::Final | Freshness::Intermediate { .. } => {
                    // No diagnostic — Final is success, Intermediate is transient (arch §7.2).
                }
            }
        }
    }
    diagnostics
}

/// Format the span-aware "constraint violated" diagnostic message emitted
/// by [`violation_diagnostics`] for a `Satisfaction::Violated` entry.
///
/// Extracted to a shared helper (rather than inlined at the call site) so
/// that the posture-lock test
/// `fea_bearing_constraint_produces_no_false_violation_or_false_pass` (in
/// `diagnostics/tests.rs`) can assert the *exact* text a false violation would
/// produce — driven from this same function — instead of a substring that
/// could silently drift out of sync with the wording here. `pub(crate)` for
/// the same reason: the server's parity lock
/// (`did_change_hover_and_completion_share_one_compile_and_one_check`)
/// renders the views' violations through it.
pub(crate) fn constraint_violated_message(entry: &reify_eval::ConstraintCheckEntry) -> String {
    match &entry.label {
        Some(label) => format!("constraint violated: {}", label),
        None => format!("constraint {} violated", entry.id),
    }
}

/// Shared `auto:` test fixtures and anti-vacuity guards — see
/// [`auto_type_param_fixtures`] for why they live outside this module.
#[cfg(test)]
pub(crate) mod auto_type_param_fixtures;

#[cfg(test)]
mod guarded_member_tests;

#[cfg(test)]
mod module_header_tests;

#[cfg(test)]
mod multi_file_tests;

#[cfg(test)]
mod tests;
