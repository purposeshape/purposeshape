//! The session's reload pipeline: every way a module enters an
//! `EngineSession` runs one compile → check → commit → telemetry → build
//! sequence (PRD docs/prds/v0_6/gui-backend-engine-modules-events-tool-contract.md
//! §4.2, §5 B2').
//!
//! The pipeline is observed through a single ordered [`TelemetryLog`] over the
//! three channels that fire unconditionally once per reload: the solve slot
//! around `check` (`solve_started` / `solve_finished`) and the two FEA
//! emitters every commit fires (including empty payloads). One successful
//! reload of a non-FEA design is therefore exactly [`ONE_RELOAD`]: a dropped
//! pipeline records fewer entries, a doubled one more, and the order pins that
//! state is committed (check finished) before telemetry fires. A rejected
//! compile records nothing.
//!
//! Every commit, injected (`load_from_compiled`) or compiled, resets the
//! session's caches through the one reset list (§5 B2).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reify_constraints::SimpleConstraintChecker;
use reify_core::ModulePath;
use reify_eval::CancellationHandle;
use reify_test_support::{
    CompiledModuleBuilder, MockGeometryKernel, TopologyTemplateBuilder, bracket_source,
};

use crate::engine::{
    CompileFailureKind, EngineSession, FeaConvergenceEmitter, FeaDiagnosticsEmitter,
    SolveCancellationSink,
};
use crate::tests::test_helpers::{
    UNPARSEABLE_SRC, rigid_mass_props_fixture_path, rigid_mass_props_session,
};
use crate::types::{FeaConvergenceInfo, FeaDiagnosticInfo, FileData};

/// What one successful reload of a non-FEA design records, in order.
const ONE_RELOAD: [&str; 4] = [
    "solve_started",
    "solve_finished",
    "fea_diagnostics",
    "fea_convergence",
];

/// A source that parses but fails to compile: the default names nothing.
const UNCOMPILABLE_SRC: &str = "structure Bolt { param mass: Length = no_such_name }";

/// One ordered log shared by the solve-slot sink and both FEA emitters.
#[derive(Clone, Default)]
struct TelemetryLog(Arc<Mutex<Vec<&'static str>>>);

impl TelemetryLog {
    fn push(&self, entry: &'static str) {
        self.0.lock().unwrap().push(entry);
    }

    fn take(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    fn install_on(&self, session: &mut EngineSession) {
        session.set_solve_cancel_sink(Arc::new(self.clone()));
        session.set_fea_diagnostics_emitter(Arc::new(self.clone()));
        session.set_fea_convergence_emitter(Arc::new(self.clone()));
    }
}

impl SolveCancellationSink for TelemetryLog {
    fn solve_started(&self, _handle: CancellationHandle) {
        self.push("solve_started");
    }

    fn solve_finished(&self) {
        self.push("solve_finished");
    }
}

impl FeaDiagnosticsEmitter for TelemetryLog {
    fn changed(&self, _payload: Vec<FeaDiagnosticInfo>) {
        self.push("fea_diagnostics");
    }
}

impl FeaConvergenceEmitter for TelemetryLog {
    fn changed(&self, _payload: Option<FeaConvergenceInfo>) {
        self.push("fea_convergence");
    }
}

fn mock_session() -> EngineSession {
    EngineSession::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(MockGeometryKernel::new())),
    )
}

/// A fresh session with a [`TelemetryLog`] installed.
fn logged_session() -> (EngineSession, TelemetryLog) {
    let mut session = mock_session();
    let log = TelemetryLog::default();
    log.install_on(&mut session);
    (session, log)
}

/// `source` written to `<fresh tempdir>/<file_name>`; the dir lives as long as
/// the returned guard.
fn source_file(file_name: &str, source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(file_name);
    std::fs::write(&path, source).unwrap();
    (dir, path)
}

fn simple_compiled_module() -> reify_compiler::CompiledModule {
    CompiledModuleBuilder::new(ModulePath::single("test"))
        .template(TopologyTemplateBuilder::new("Simple").build())
        .build()
}

#[test]
fn every_reload_entry_point_runs_the_pipeline_exactly_once() {
    let bracket = super::examples_path("bracket.ri");
    let bracket_str = bracket.to_str().unwrap();

    let (mut session, log) = logged_session();
    session
        .load_from_source(bracket_source(), "bracket")
        .expect("load_from_source");
    assert_eq!(log.take(), ONE_RELOAD, "load_from_source");

    session
        .update_source("bracket.ri", bracket_source())
        .expect("update_source on a load_from_source session (single-file branch)");
    assert_eq!(log.take(), ONE_RELOAD, "update_source, single-file branch");

    let (mut session, log) = logged_session();
    session.load_file(&bracket).expect("load_file");
    assert_eq!(log.take(), ONE_RELOAD, "load_file");

    session
        .update_source(bracket_str, bracket_source())
        .expect("update_source on a load_file session (multi-file branch)");
    assert_eq!(log.take(), ONE_RELOAD, "update_source, multi-file branch");

    let (mut session, log) = logged_session();
    session
        .open_document_even_if_rejected(&bracket)
        .expect("open_document_even_if_rejected");
    assert_eq!(log.take(), ONE_RELOAD, "open_document_even_if_rejected");

    let (mut session, log) = logged_session();
    session
        .load_from_compiled(simple_compiled_module(), "test")
        .expect("load_from_compiled");
    assert_eq!(log.take(), ONE_RELOAD, "load_from_compiled");
}

#[test]
fn a_rejected_compile_runs_no_part_of_the_pipeline() {
    let (_dir, broken_path) = source_file("broken.ri", UNPARSEABLE_SRC);

    let (mut from_source, from_source_log) = logged_session();
    let from_source_err = from_source
        .load_from_source(UNPARSEABLE_SRC, "broken")
        .expect_err("load_from_source of unparseable text");

    let (mut from_file, from_file_log) = logged_session();
    let from_file_err = from_file
        .load_file(&broken_path)
        .expect_err("load_file of unparseable text");

    let (mut single_file, single_file_log) = logged_session();
    single_file
        .load_from_source(bracket_source(), "bracket")
        .expect("prime");
    single_file_log.take();
    let single_file_err = single_file
        .update_source("bracket.ri", UNPARSEABLE_SRC)
        .expect_err("update_source of unparseable text, single-file branch");

    let bracket = super::examples_path("bracket.ri");
    let (mut with_imports, with_imports_log) = logged_session();
    with_imports.load_file(&bracket).expect("prime");
    with_imports_log.take();
    let with_imports_err = with_imports
        .update_source(bracket.to_str().unwrap(), UNPARSEABLE_SRC)
        .expect_err("update_source of unparseable text, multi-file branch");

    for (entry_point, err, session, log) in [
        (
            "load_from_source",
            from_source_err,
            &from_source,
            &from_source_log,
        ),
        ("load_file", from_file_err, &from_file, &from_file_log),
        (
            "update_source, single-file branch",
            single_file_err,
            &single_file,
            &single_file_log,
        ),
        (
            "update_source, multi-file branch",
            with_imports_err,
            &with_imports,
            &with_imports_log,
        ),
    ] {
        assert!(
            err.starts_with("Parse errors"),
            "{entry_point}: Err must report the parse failure, got {err:?}"
        );
        assert_eq!(
            log.take(),
            Vec::<&str>::new(),
            "{entry_point}: a rejected compile must neither solve nor emit"
        );
        assert!(
            session.compile_failure_for_test().is_some(),
            "{entry_point}: a rejected compile must be recorded for the diagnostics panel"
        );
    }
}

#[test]
fn both_compile_helpers_reject_compile_errors_alike() {
    let (_dir, simple_path) = source_file("simple.ri", UNCOMPILABLE_SRC);

    let mut single_file = mock_session();
    let single_file_err = single_file
        .load_from_source(UNCOMPILABLE_SRC, "simple")
        .expect_err("load_from_source of uncompilable text");

    let mut with_imports = mock_session();
    let with_imports_err = with_imports
        .load_file(&simple_path)
        .expect_err("load_file of uncompilable text");

    assert!(
        single_file_err.starts_with("Compile errors"),
        "the source must parse and fail compile, got {single_file_err:?}"
    );
    assert_eq!(single_file_err, with_imports_err);

    let single_file_diags = &single_file.compile_failure_for_test().unwrap().diags;
    let with_imports_diags = &with_imports.compile_failure_for_test().unwrap().diags;
    assert!(
        !single_file_diags.is_empty(),
        "a rejected compile carries its diagnostics"
    );
    assert_eq!(single_file_diags, with_imports_diags);
    assert!(
        single_file_diags.iter().all(|d| d.severity == "Error"),
        "only error-severity diagnostics reject a compile, got {single_file_diags:?}"
    );
}

/// A rigid-body session that has also read its mechanism descriptors,
/// rejected a live edit and recorded a reload error, so each reset-list entry
/// the tests observe has something to clear.
fn primed_rigid_session() -> EngineSession {
    let fixture = rigid_mass_props_fixture_path();
    let mut session = rigid_mass_props_session();
    session.load_file(&fixture).expect("load rigid fixture");
    session.get_mechanism_descriptors();
    session
        .update_source(fixture.to_str().unwrap(), UNPARSEABLE_SRC)
        .expect_err("update_source of unparseable text");
    session.record_reload_error("stale".into());
    session
}

/// The resets a commit performs, as observed through the session's accessors.
/// Parse-derived caches are left out: `load_from_compiled` commits no source.
fn observed_resets(session: &EngineSession) -> (Vec<reify_core::ValueCellId>, bool, bool, bool) {
    let mut retained: Vec<_> = session
        .geometry_derived_cache_for_test()
        .keys()
        .cloned()
        .collect();
    retained.sort();
    (
        retained,
        session.compile_failure_for_test().is_none(),
        session.is_stale(),
        session.consumed_idents_cache_for_test().is_none(),
    )
}

#[test]
fn load_from_compiled_resets_like_commit_state() {
    const SRC: &str = "structure Bolt { param mass: Length = 1mm }";

    let mut injected = primed_rigid_session();
    let mut compiled_from_source = primed_rigid_session();
    assert!(
        !injected.geometry_derived_cache_for_test().is_empty(),
        "precondition: the rigid fixture must leave mass-prop values retained"
    );

    let parsed = reify_compiler::parse_with_stdlib(SRC, ModulePath::single("simple"));
    let compiled = reify_compiler::compile_with_stdlib_checked(&parsed, &SimpleConstraintChecker);
    assert!(
        compiled.diagnostics.is_empty(),
        "load_from_compiled requires a diagnostic-free module, got {:?}",
        compiled.diagnostics
    );

    injected
        .load_from_compiled(compiled, "simple")
        .expect("load_from_compiled");
    compiled_from_source
        .load_from_source(SRC, "simple")
        .expect("load_from_source");

    let leaked: Vec<_> = injected.geometry_derived_cache_for_test().keys().collect();
    assert!(
        leaked.is_empty(),
        "load_from_compiled kept the previous module's geometry-derived values: {leaked:?}"
    );
    assert_eq!(
        observed_resets(&injected),
        observed_resets(&compiled_from_source),
        "load_from_compiled and load_from_source must reset the same state"
    );
}

/// `load_from_compiled` breaks `module_name` before it builds the state it
/// returns, so that build — like every later one on the session — runs over
/// the unresolved source: an injected module carrying a diagnostic trips
/// `get_diagnostics`' unresolved-source assert during the load itself.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "resolve_source returned None with non-empty diagnostics")]
fn load_from_compiled_builds_its_state_over_the_unresolved_source() {
    let compiled = CompiledModuleBuilder::new(ModulePath::single("test"))
        .template(TopologyTemplateBuilder::new("Simple").build())
        .diagnostic(reify_core::Diagnostic::warning("injected"))
        .build();
    let _ = mock_session().load_from_compiled(compiled, "test");
}

#[test]
fn opening_a_rejected_file_drops_the_loaded_document_and_adopts_it_uncompiled() {
    let mut session = primed_rigid_session();
    assert!(
        !session.geometry_derived_cache_for_test().is_empty(),
        "precondition: the rigid fixture must leave mass-prop values retained"
    );
    assert!(
        session.consumed_idents_cache_for_test().is_some(),
        "precondition: the mechanism-descriptor read must leave consumed idents cached"
    );
    assert!(
        session.parsed_cache_for_test().is_some()
            && session.line_offsets_cache_for_test().is_some(),
        "precondition: the loaded document's parse-derived caches must be installed"
    );
    let log = TelemetryLog::default();
    log.install_on(&mut session);
    log.take();
    let (_dir, broken) = source_file("broken.ri", UNPARSEABLE_SRC);

    let state = session
        .open_document_even_if_rejected(&broken)
        .expect("a readable file opens even when the engine rejects its source");

    assert!(
        state.meshes.is_empty(),
        "the previous document's meshes must not be served"
    );
    assert!(
        state.values.is_empty(),
        "the previous document's values must not be served"
    );
    assert_eq!(
        state.files,
        vec![FileData {
            path: "broken.ri".to_owned(),
            content: UNPARSEABLE_SRC.to_owned(),
        }]
    );
    assert!(
        !state.compile_diagnostics.is_empty(),
        "the rejection's diagnostics must reach the diagnostics panel"
    );
    assert!(
        state
            .compile_diagnostics
            .iter()
            .all(|d| d.severity == "Error" && d.file_path == "broken.ri"),
        "every diagnostic is the opened file's error, got {:?}",
        state.compile_diagnostics
    );

    let failure = session
        .compile_failure_for_test()
        .expect("the rejection is recorded");
    assert_eq!(failure.kind, CompileFailureKind::ColdStart);
    assert_eq!(failure.source, UNPARSEABLE_SRC);
    assert!(
        session.geometry_derived_cache_for_test().is_empty(),
        "the previous document's geometry-derived values must be dropped"
    );
    assert!(
        !session.is_stale(),
        "the previous document's reload error must be dropped"
    );
    assert!(
        session.consumed_idents_cache_for_test().is_none(),
        "the previous document's consumed idents must be dropped"
    );
    assert!(
        session.parsed_cache_for_test().is_none()
            && session.line_offsets_cache_for_test().is_none(),
        "the previous document's parse-derived caches must be dropped"
    );
    assert_eq!(
        log.take(),
        Vec::<&str>::new(),
        "a rejected compile must neither solve nor emit"
    );
}

#[test]
fn a_repaired_buffer_compiles_as_the_opened_file() {
    let mut session = mock_session();
    session
        .load_file(&super::examples_path("bracket.ri"))
        .expect("load bracket");

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("helper.ri"),
        "pub structure Helper { param x: Length = 10mm }\n",
    )
    .unwrap();
    let main = dir.path().join("main.ri");
    std::fs::write(&main, format!("import helper\n{UNPARSEABLE_SRC}\n")).unwrap();
    let main_str = main.to_str().unwrap();

    let opened = session
        .open_document_even_if_rejected(&main)
        .expect("open the rejected main.ri");
    assert!(
        !opened.compile_diagnostics.is_empty()
            && opened
                .compile_diagnostics
                .iter()
                .all(|d| d.severity == "Error"),
        "the open carries the rejection's errors, got {:?}",
        opened.compile_diagnostics
    );

    session
        .update_source(main_str, "import helper\nstructure {\n")
        .expect_err("a still-broken edit is rejected");
    let still_broken = session
        .build_gui_state()
        .expect("build after a rejected edit");
    assert!(
        still_broken.meshes.is_empty(),
        "a second rejected edit must not serve the bracket's meshes"
    );
    assert!(
        !still_broken.compile_diagnostics.is_empty()
            && still_broken
                .compile_diagnostics
                .iter()
                .all(|d| d.file_path == "main.ri"),
        "the rejected edit is a cold start of main.ri, got {:?}",
        still_broken.compile_diagnostics
    );

    let repaired = session
        .update_source(
            main_str,
            "import helper\nstructure Top { sub h = Helper() }\n",
        )
        .expect("the repaired buffer compiles");
    let x = repaired
        .values
        .iter()
        .find(|v| v.name == "x" && v.entity_path == "Helper")
        .expect("the import resolves from main.ri's directory");
    assert_eq!((x.value.as_str(), x.unit.as_str()), ("10", "mm"));
    assert!(
        repaired
            .values
            .iter()
            .all(|v| !v.entity_path.starts_with("Bracket")),
        "the repaired buffer compiles as main.ri, not as the bracket"
    );
}

#[test]
fn an_accepted_open_after_an_adopted_rejection_runs_the_one_reload_pipeline() {
    let (_dir, broken) = source_file("broken.ri", UNPARSEABLE_SRC);
    let (mut session, log) = logged_session();
    session
        .open_document_even_if_rejected(&broken)
        .expect("adopt the rejected broken.ri");
    log.take();

    let state = session
        .open_document_even_if_rejected(&super::examples_path("bracket.ri"))
        .expect("open the bracket");

    assert_eq!(log.take(), ONE_RELOAD);
    assert!(
        session.compile_failure_for_test().is_none(),
        "the commit must clear the adopted rejection"
    );
    assert!(
        !state.values.is_empty(),
        "the bracket's values must be served"
    );
    assert!(
        state
            .compile_diagnostics
            .iter()
            .all(|d| d.severity != "Error" && d.file_path != "broken.ri"),
        "no diagnostic of the adopted rejection survives, got {:?}",
        state.compile_diagnostics
    );
    assert!(
        state.files.iter().all(|f| f.path != "broken.ri"),
        "the adopted file must not be served, got {:?}",
        state.files
    );
    assert_eq!(
        state
            .files
            .iter()
            .filter(|f| f.path == "bracket.ri")
            .count(),
        1,
        "the bracket is the served file, got {:?}",
        state.files
    );
}

#[test]
fn opening_an_unreadable_file_leaves_the_loaded_document() {
    let mut session = mock_session();
    session
        .load_file(&super::examples_path("bracket.ri"))
        .expect("load bracket");
    let bracket_values = session.build_gui_state().expect("bracket state").values;
    assert!(
        !bracket_values.is_empty(),
        "precondition: the bracket has values"
    );
    let dir = tempfile::tempdir().unwrap();

    let err = session
        .open_document_even_if_rejected(&dir.path().join("missing.ri"))
        .expect_err("an unreadable file does not open");

    assert!(err.starts_with("Error reading"), "got {err:?}");
    assert!(session.compile_failure_for_test().is_none());
    assert_eq!(
        session.build_gui_state().expect("bracket state").values,
        bracket_values,
        "the loaded document is untouched"
    );
}

// ── The files an open design's imports come from, and its recompile when one of
// them changes (task 13162) ──

const TWO_IMPORTS_SRC: &str = "import helper\nimport parts.bolt\n\
    structure Top { sub h = Helper()\nsub b = Bolt() }\n";
const BOLT_ONLY_SRC: &str = "import parts.bolt\nstructure Top { sub b = Bolt() }\n";
/// [`TWO_IMPORTS_SRC`] with an import of `broken.ri`, which fails to parse.
const BROKEN_IMPORT_SRC: &str = "import helper\nimport parts.bolt\nimport broken\n\
    structure Top { sub h = Helper()\nsub b = Bolt() }\n";
const HELPER_SRC: &str = "pub structure Helper { param x: Length = 10mm }\n";
const HELPER_99_SRC: &str = "pub structure Helper { param x: Length = 99mm }\n";

/// A project directory whose entry, `main.ri`, a session has loaded.
struct LoadedProject {
    dir: tempfile::TempDir,
    session: EngineSession,
}

impl LoadedProject {
    /// `main_src` beside `helper.ri`, `parts/bolt.ri` and an unparseable
    /// `broken.ri`.
    fn new(main_src: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("parts")).unwrap();
        for (file, source) in [
            ("main.ri", main_src),
            ("helper.ri", HELPER_SRC),
            (
                "parts/bolt.ri",
                "pub structure Bolt { param d: Length = 5mm }\n",
            ),
            ("broken.ri", UNPARSEABLE_SRC),
        ] {
            std::fs::write(dir.path().join(file), source).unwrap();
        }
        let mut session = mock_session();
        session
            .load_file(&dir.path().join("main.ri"))
            .expect("load main.ri");
        LoadedProject { dir, session }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir.path().join(file)
    }

    fn update_main(&mut self, source: &str) -> Result<crate::types::GuiState, String> {
        let main = self.path("main.ri");
        self.session.update_source(main.to_str().unwrap(), source)
    }

    /// The session's import files, relative to the project directory.
    fn import_files(&self) -> Vec<String> {
        self.session
            .import_files()
            .iter()
            .map(|file| {
                let file = file.strip_prefix(self.dir.path()).expect("a project file");
                file.to_str().unwrap().to_owned()
            })
            .collect()
    }
}

fn helper_x(state: &crate::types::GuiState) -> Option<&str> {
    state
        .values
        .iter()
        .find(|v| v.cell_id == "Helper.x")
        .map(|v| v.value.as_str())
}

#[test]
fn import_files_follow_the_accepted_source() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    assert_eq!(project.import_files(), ["helper.ri", "parts/bolt.ri"]);

    project
        .update_main(BOLT_ONLY_SRC)
        .expect("drop the helper import");
    assert_eq!(project.import_files(), ["parts/bolt.ri"]);
}

#[test]
fn import_files_of_a_rejected_source_join_the_loaded_programs() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let with_broken = ["helper.ri", "parts/bolt.ri", "broken.ri"];

    project
        .update_main(BROKEN_IMPORT_SRC)
        .expect_err("an import that fails to parse rejects the entry");
    assert_eq!(project.import_files(), with_broken);

    project
        .update_main(UNPARSEABLE_SRC)
        .expect_err("the entry itself no longer parses");
    assert_eq!(
        project.import_files(),
        with_broken,
        "an unparseable entry names no imports, so it drops none already known"
    );
}

#[test]
fn import_files_of_a_design_opened_with_a_broken_import_are_its_own() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let other = project.path("other.ri");
    std::fs::write(&other, "import broken\nstructure Other {}\n").unwrap();

    project
        .session
        .open_document_even_if_rejected(&other)
        .expect("a rejected source still opens");

    assert_eq!(project.import_files(), ["broken.ri"]);
}

/// The debug door refuses a file the engine rejects and keeps the open design,
/// but the session records the refused file's text as a compile failure.
#[test]
fn a_refused_load_of_another_file_contributes_neither_its_imports_nor_its_text() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let other = project.path("other.ri");
    std::fs::write(&other, "import broken\nstructure Other {}\n").unwrap();

    project
        .session
        .load_file(&other)
        .expect_err("load_file refuses a rejected source");

    assert_eq!(project.import_files(), ["helper.ri", "parts/bolt.ri"]);
    let state = project
        .session
        .recompile_entry()
        .expect("main.ri still compiles");
    assert_eq!(helper_x(&state), Some("10"));
}

#[test]
fn a_design_without_imports_or_a_closed_one_has_no_import_files() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);

    project
        .update_main("structure Top { param x: Length = 1mm }\n")
        .expect("an import-free entry");
    assert_eq!(project.session.import_files(), Vec::<PathBuf>::new());

    project
        .update_main(TWO_IMPORTS_SRC)
        .expect("import them again");
    project.session.close_document().expect("close");
    assert_eq!(project.session.import_files(), Vec::<PathBuf>::new());
}

#[test]
fn recompiling_the_entry_brings_in_the_imports_as_they_are_on_disk() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let edited = format!("{TWO_IMPORTS_SRC}structure Unsaved {{ param u: Length = 7mm }}\n");
    project
        .update_main(&edited)
        .expect("an edit that is not on disk");
    std::fs::write(project.path("helper.ri"), HELPER_99_SRC).unwrap();

    let state = project.session.recompile_entry().expect("recompile");

    assert_eq!(helper_x(&state), Some("99"));
    assert!(
        state.values.iter().any(|v| v.cell_id == "Unsaved.u"),
        "the entry text is the session's, not the file's"
    );
}

#[test]
fn recompiling_the_entry_compiles_the_text_it_last_rejected() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let renamed = "import helper\nstructure Top { sub a = Assist() }\n";
    project
        .update_main(renamed)
        .expect_err("helper.ri declares no Assist yet");
    std::fs::write(
        project.path("helper.ri"),
        "pub structure Assist { param x: Length = 10mm }\n",
    )
    .unwrap();

    let state = project.session.recompile_entry().expect("recompile");

    assert!(state.values.iter().any(|v| v.cell_id == "Assist.x"));
    assert_eq!(state.files[0].content, renamed);
}

#[test]
fn recompiling_the_entry_without_a_document_is_refused() {
    mock_session()
        .recompile_entry()
        .expect_err("there is no entry to recompile");
}

#[test]
fn an_import_reload_is_a_no_op_only_for_the_text_already_compiled_in() {
    let mut project = LoadedProject::new(TWO_IMPORTS_SRC);
    let helper = project.path("helper.ri");
    let is_no_op = |project: &LoadedProject, file: &PathBuf, content: &str| {
        project
            .session
            .import_reload_would_be_a_no_op(file, content)
    };

    assert!(is_no_op(&project, &helper, HELPER_SRC));
    assert!(!is_no_op(&project, &helper, HELPER_99_SRC));
    let broken = project.path("broken.ri");
    assert!(
        !is_no_op(&project, &broken, UNPARSEABLE_SRC),
        "the program holds no such file"
    );

    project.session.record_reload_error("a panic".to_owned());
    assert!(
        !is_no_op(&project, &helper, HELPER_SRC),
        "a recompile would clear the reload error"
    );

    project.update_main(TWO_IMPORTS_SRC).expect("recompile");
    assert!(is_no_op(&project, &helper, HELPER_SRC));
    project
        .update_main(UNPARSEABLE_SRC)
        .expect_err("a rejected entry");
    assert!(
        !is_no_op(&project, &helper, HELPER_SRC),
        "a recompile would answer the rejection"
    );
}
