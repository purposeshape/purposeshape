//! A change on disk to a module the open design imports: it recompiles the
//! design's entry, and it reaches that module's editor tab.
//!
//! Everything here goes through the queued requests the GUI submits, driven by
//! a [`ManualQueue`] on the test thread.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reify_constraints::SimpleConstraintChecker;
use reify_core::DiagnosticInfo;
use reify_test_support::MockGeometryKernel;

use crate::commands::{
    InitialFileLoadFailureSlot, begin_initial_file_load, close_document_evaluation,
    disk_reload_edit, disk_removal_edit, editor_source_edit, get_initial_state_impl,
    open_file_engine_impl, open_file_evaluation,
};
use crate::engine::EngineSession;
use crate::eval_queue::EditOrder;
use crate::tests::test_helpers::{
    ANTI_WEDGE, ManualQueue, UNPARSEABLE_SRC, Watch, WatchLog, is_watch_resource_exhaustion,
    settled,
};
use crate::types::ValueData;
use crate::watcher::{FileEvent, FileWatcher, WatchedFiles, repoint_watcher};

const MAIN: &str =
    "import helper\nstructure Top { sub h = Helper()\nparam top_size: Length = 10mm }\n";
const HELPER: &str = "pub structure Helper { param x: Length = 10mm }\n";
const HELPER_99: &str = "pub structure Helper { param x: Length = 99mm }\n";

const BOLT: &str = "pub structure Bolt { param d: Length = 5mm }\n";
const MAIN_WITH_BOLT: &str = "import helper\nimport parts.bolt\n\
    structure Top { sub h = Helper()\nsub b = Bolt()\nparam top_size: Length = 10mm }\n";

const HELPER_X: &str = "Helper.x";
const TOP_SIZE: &str = "Top.top_size";

/// A design's files in a canonical directory of their own, an engine to open it
/// in, the queue its requests run on, and what they told the file watcher.
struct Design {
    _dir: tempfile::TempDir,
    root: PathBuf,
    engine: Arc<Mutex<EngineSession>>,
    rig: ManualQueue,
    watch: WatchLog,
}

impl Design {
    /// `files`, as `(path below the root, text)`, with nothing opened yet.
    fn on_disk(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let design = Design {
            root: std::fs::canonicalize(dir.path()).expect("canonicalize the tempdir"),
            _dir: dir,
            engine: Arc::new(Mutex::new(EngineSession::new(
                reify_eval::SolverPosture::SolverFree,
                Box::new(SimpleConstraintChecker),
                Some(Box::new(MockGeometryKernel::new())),
            ))),
            rig: ManualQueue::new(),
            watch: WatchLog::default(),
        };
        for (file, text) in files {
            design.write(file, text);
        }
        design
    }

    /// `files` with `main.ri`, one of them, opened as the GUI opens a file.
    fn opened(files: &[(&str, &str)]) -> Self {
        let design = Self::on_disk(files);
        open_file_engine_impl(&design.engine, &design.path("main.ri").to_string_lossy())
            .expect("open main.ri");
        design
    }

    fn path(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.path(file);
        std::fs::create_dir_all(path.parent().expect("a file in the root")).expect("create dirs");
        std::fs::write(path, text).expect("write a design file");
    }

    /// Run the watcher's reload of `file` and give its reply.
    fn reload(&self, file: &str) -> Result<(), String> {
        let ticket = self.rig.queue.submit(disk_reload_edit(
            Arc::clone(&self.engine),
            self.path(file),
            self.watch.follow(),
        ));
        self.rig.executor.run_pending();
        settled(ticket)
    }

    /// Remove `file` from disk, run what the watcher queues for that, and give
    /// its reply.
    fn remove(&self, file: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(file)).expect("remove a design file");
        let ticket = self.rig.queue.submit(disk_removal_edit(
            Arc::clone(&self.engine),
            self.path(file),
            self.watch.follow(),
        ));
        self.rig.executor.run_pending();
        settled(ticket)
    }

    /// Run the editor's sync of an unsaved `text` for `main.ri` and give its
    /// reply.
    fn sync_main(&self, text: &str) -> Result<(), String> {
        let ticket = self.rig.queue.submit(editor_source_edit(
            Arc::clone(&self.engine),
            self.path("main.ri").to_string_lossy().into_owned(),
            text.to_owned(),
            EditOrder { epoch: 1, seq: 1 },
            self.watch.follow(),
        ));
        self.rig.executor.run_pending();
        settled(ticket)
    }

    /// The design's files with these `imports`, as the file watcher is handed
    /// them.
    fn files(&self, imports: &[&str]) -> WatchedFiles {
        WatchedFiles {
            entry: self.path("main.ri"),
            imports: imports.iter().map(|file| self.path(file)).collect(),
        }
    }

    /// Assert that the last thing the file watcher was told is to follow
    /// `main.ri` and `imports`.
    #[track_caller]
    fn assert_followed(&self, imports: &[&str]) {
        assert_eq!(
            self.watch.told().last(),
            Some(&Watch::Followed(self.files(imports)))
        );
    }

    /// The newest published value of `cell`, as `(value, unit)`.
    fn published(&self, cell: &str) -> Option<(String, String)> {
        self.rig.observer.published_value(cell).map(value_and_unit)
    }

    /// The engine's current value of `cell`, as `(value, unit)`.
    fn current(&self, cell: &str) -> Option<(String, String)> {
        get_initial_state_impl(&self.engine)
            .expect("the current state")
            .values
            .into_iter()
            .find(|value| value.cell_id == cell)
            .map(value_and_unit)
    }

    fn is_stale(&self) -> bool {
        crate::engine_lock::with_engine_lock(&self.engine, |session| session.is_stale())
            .expect("the engine lock")
    }

    /// The error diagnostics in the engine's current state.
    fn errors(&self) -> Vec<DiagnosticInfo> {
        get_initial_state_impl(&self.engine)
            .expect("the current state")
            .compile_diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == "Error")
            .collect()
    }

    /// Assert that the design compiles: not stale, and no error diagnostic.
    fn assert_healthy(&self) {
        assert!(!self.is_stale(), "the design must not be stale");
        assert_eq!(self.errors(), []);
    }
}

fn value_and_unit(value: ValueData) -> (String, String) {
    (value.value, value.unit)
}

fn mm(value: &str) -> Option<(String, String)> {
    Some((value.to_string(), "mm".to_string()))
}

/// Reproduces defect explore:20261227T133259:1.
#[test]
fn a_disk_change_to_an_imported_module_recompiles_the_open_design() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);
    assert_eq!(design.current(HELPER_X), mm("10"));

    design.write("helper.ri", HELPER_99);
    let reply = design.reload("helper.ri");

    assert_eq!(reply, Ok(()));
    assert_eq!(design.published(HELPER_X), mm("99"));
    assert_eq!(
        design.current(TOP_SIZE),
        mm("10"),
        "the entry was recompiled; the import's text was not compiled as the entry"
    );
    design.assert_healthy();
}

#[test]
fn an_unsaved_entry_buffer_survives_a_change_to_an_import() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);
    assert_eq!(design.sync_main(&MAIN.replace("10mm", "20mm")), Ok(()));

    design.write("helper.ri", HELPER_99);
    assert_eq!(design.reload("helper.ri"), Ok(()));

    assert_eq!(design.published(HELPER_X), mm("99"));
    assert_eq!(design.current(TOP_SIZE), mm("20"));
}

#[test]
fn breaking_then_repairing_an_import_leaves_no_failure() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);

    design.write("helper.ri", UNPARSEABLE_SRC);
    assert_eq!(design.reload("helper.ri"), Ok(()));
    assert!(design.is_stale());
    assert_ne!(design.errors(), [], "the broken import is reported");
    assert_eq!(design.current(HELPER_X), mm("10"), "the last good value");

    design.write("helper.ri", HELPER_99);
    assert_eq!(design.reload("helper.ri"), Ok(()));
    design.assert_healthy();
    assert_eq!(design.published(HELPER_X), mm("99"));
}

#[test]
fn saving_the_import_half_of_a_rename_clears_the_failure_the_entry_half_left() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);

    design.write("main.ri", &MAIN.replace("Helper", "Assist"));
    assert_eq!(design.reload("main.ri"), Ok(()));
    assert!(design.is_stale(), "helper.ri declares no Assist yet");

    design.write("helper.ri", &HELPER_99.replace("Helper", "Assist"));
    assert_eq!(design.reload("helper.ri"), Ok(()));
    design.assert_healthy();
    assert_eq!(design.published("Assist.x"), mm("99"));
}

#[test]
fn repairing_an_import_that_was_broken_at_open_compiles_the_design() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", UNPARSEABLE_SRC)]);
    assert_ne!(
        design.errors(),
        [],
        "the design opened with its import broken"
    );

    design.write("helper.ri", HELPER_99);
    assert_eq!(design.reload("helper.ri"), Ok(()));

    design.assert_healthy();
    assert_eq!(design.published(HELPER_X), mm("99"));
    assert_eq!(design.published(TOP_SIZE), mm("10"));
}

#[test]
fn a_change_to_a_module_an_import_imports_recompiles_the_design() {
    let design = Design::opened(&[
        ("main.ri", MAIN),
        (
            "helper.ri",
            "import deep\npub structure Helper { param x: Length = depth(1mm) }\n",
        ),
        ("deep.ri", "pub fn depth(d: Length) -> Length { d }\n"),
    ]);
    assert_eq!(design.current(HELPER_X), mm("1"));

    design.write("deep.ri", "pub fn depth(d: Length) -> Length { d * 2.0 }\n");
    assert_eq!(design.reload("deep.ri"), Ok(()));

    assert_eq!(design.published(HELPER_X), mm("2"));
}

/// One gesture often writes several files, such as a rename across a design:
/// the first reload reads them all, so the others have nothing left to do.
#[test]
fn an_import_already_compiled_in_recompiles_nothing() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);
    design.write("main.ri", &MAIN.replace("10mm", "20mm"));
    design.write("helper.ri", HELPER_99);
    assert_eq!(design.reload("main.ri"), Ok(()));
    assert_eq!(design.published(HELPER_X), mm("99"));
    let published = design.rig.observer.deltas().len();

    assert_eq!(design.reload("helper.ri"), Ok(()));

    assert_eq!(design.rig.observer.deltas().len(), published);
}

/// Reproduces defect explore:20261227T133259:2: `file-changed`, which flags an
/// editor tab as changed on disk, goes out once per change the watcher delivers.
#[test]
fn opening_a_design_watches_the_modules_it_imports() {
    let design = Design::on_disk(&[
        ("main.ri", MAIN_WITH_BOLT),
        ("helper.ri", HELPER),
        ("parts/bolt.ri", BOLT),
    ]);
    let slot: Arc<Mutex<Option<FileWatcher>>> = Arc::default();
    let (events, delivered) = std::sync::mpsc::channel();
    let (watching, watch_started) = std::sync::mpsc::channel();

    let ticket = design.rig.queue.submit(open_file_evaluation(
        Arc::clone(&design.engine),
        design.path("main.ri").to_string_lossy().into_owned(),
        {
            let slot = Arc::clone(&slot);
            move |followed| {
                let started = repoint_watcher(&slot, followed, move |event| {
                    let _ = events.send(event);
                });
                watching.send(started).expect("report the watch");
            }
        },
    ));
    design.rig.executor.run_pending();
    settled(ticket).expect("the open should succeed");
    if let Err(error) = watch_started.recv().expect("the open follows the design") {
        assert!(
            is_watch_resource_exhaustion(&error),
            "watching the design failed: {error}"
        );
        eprintln!("SKIP: inotify resources exhausted: {error}");
        return;
    }

    for (file, text) in [
        ("helper.ri", HELPER_99),
        (
            "parts/bolt.ri",
            "pub structure Bolt { param d: Length = 6mm }\n",
        ),
    ] {
        design.write(file, text);
        let changed = FileEvent::Changed(design.path(file));
        let arrived = std::iter::from_fn(|| delivered.recv_timeout(ANTI_WEDGE).ok())
            .any(|event| event == changed);
        assert!(arrived, "no change to {file} was delivered");
    }
}

// ── Which files the watch is handed ──

#[test]
fn an_edit_that_changes_the_imports_changes_what_is_followed() {
    let design = Design::opened(&[
        ("main.ri", MAIN),
        ("helper.ri", HELPER),
        ("parts/bolt.ri", BOLT),
    ]);

    assert_eq!(design.sync_main(MAIN_WITH_BOLT), Ok(()));
    design.assert_followed(&["helper.ri", "parts/bolt.ri"]);

    assert_eq!(design.sync_main(MAIN), Ok(()));
    design.assert_followed(&["helper.ri"]);
}

#[test]
fn a_disk_reload_that_changes_the_imports_changes_what_is_followed() {
    let design = Design::opened(&[
        ("main.ri", MAIN),
        ("helper.ri", HELPER),
        ("parts/bolt.ri", BOLT),
    ]);

    design.write("main.ri", MAIN_WITH_BOLT);
    assert_eq!(design.reload("main.ri"), Ok(()));
    design.assert_followed(&["helper.ri", "parts/bolt.ri"]);

    design.write("helper.ri", &format!("import parts.bolt\n{HELPER_99}"));
    design.write("main.ri", MAIN);
    assert_eq!(design.reload("helper.ri"), Ok(()));
    assert_eq!(design.reload("main.ri"), Ok(()));
    design.assert_followed(&["helper.ri", "parts/bolt.ri"]);
}

#[test]
fn an_entry_that_starts_importing_a_broken_file_is_followed_together_with_it() {
    let design = Design::opened(&[
        ("main.ri", MAIN),
        ("helper.ri", HELPER),
        ("broken.ri", UNPARSEABLE_SRC),
    ]);

    assert_eq!(design.sync_main(&format!("import broken\n{MAIN}")), Ok(()));

    assert!(design.is_stale());
    design.assert_followed(&["helper.ri", "broken.ri"]);
}

/// The import a user writes before the file it names.
#[test]
fn an_import_of_a_file_that_does_not_exist_yet_is_followed_until_it_does() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);

    design.write("main.ri", &format!("import later\n{MAIN}"));
    assert_eq!(design.reload("main.ri"), Ok(()));
    assert!(design.is_stale());
    design.assert_followed(&["helper.ri", "later.ri", "later/mod.ri"]);

    design.write("later.ri", BOLT);
    assert_eq!(design.reload("later.ri"), Ok(()));
    design.assert_healthy();
    design.assert_followed(&["later.ri", "helper.ri"]);
}

#[test]
fn a_design_opened_while_its_import_is_broken_is_followed_together_with_it() {
    let design = Design::on_disk(&[("main.ri", MAIN), ("helper.ri", UNPARSEABLE_SRC)]);

    let open = design.rig.queue.submit(open_file_evaluation(
        Arc::clone(&design.engine),
        design.path("main.ri").to_string_lossy().into_owned(),
        design.watch.follow(),
    ));
    design.rig.executor.run_pending();

    settled(open).expect("a rejected source still opens");
    design.assert_followed(&["helper.ri"]);
}

/// The load follows its files inside its own job, so a close queued behind it
/// is the last thing the file watcher hears of.
#[test]
fn a_close_queued_behind_the_launch_file_stops_the_watch_the_load_started() {
    let design = Design::on_disk(&[("main.ri", MAIN), ("helper.ri", HELPER)]);

    let (_, load) = begin_initial_file_load(
        &design.rig.queue,
        Arc::clone(&design.engine),
        Arc::new(InitialFileLoadFailureSlot::default()),
        design.path("main.ri").to_str().expect("a UTF-8 path"),
        design.watch.follow(),
    )
    .expect("main.ri is a .ri file");
    let close = design.rig.queue.submit(close_document_evaluation(
        Arc::clone(&design.engine),
        design.watch.stop(),
    ));
    design.rig.executor.run_pending();

    settled(load).expect("the load should succeed");
    settled(close).expect("the close should succeed");
    assert_eq!(
        design.watch.told(),
        [
            Watch::Followed(design.files(&["helper.ri"])),
            Watch::Stopped
        ]
    );
}

#[test]
fn a_disk_reload_queued_behind_a_close_follows_nothing() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);
    let close = design.rig.queue.submit(close_document_evaluation(
        Arc::clone(&design.engine),
        design.watch.stop(),
    ));

    design.write("helper.ri", HELPER_99);
    design
        .reload("helper.ri")
        .expect_err("a reload with no document open is refused");

    settled(close).expect("the close should succeed");
    assert_eq!(design.watch.told(), [Watch::Stopped]);
}

// ── Removing one of the design's files ──

#[test]
fn removing_an_import_reports_that_the_design_no_longer_compiles_until_it_is_back() {
    let design = Design::opened(&[("main.ri", MAIN), ("helper.ri", HELPER)]);

    assert_eq!(design.remove("helper.ri"), Ok(()));

    assert!(design.is_stale());
    let errors = design.errors();
    assert!(
        errors.iter().any(|e| e.message.contains("helper")),
        "an error must name the missing module, got {errors:?}"
    );
    assert!(
        !design.rig.observer.deltas().is_empty(),
        "the frontend must be told"
    );
    assert_eq!(design.current(HELPER_X), mm("10"), "the last good value");
    design.assert_followed(&["helper.ri", "helper/mod.ri"]);

    design.write("helper.ri", HELPER);
    assert_eq!(design.reload("helper.ri"), Ok(()));
    design.assert_healthy();
}

/// The watcher reports the removal of any `.ri` file in a directory it watches.
#[test]
fn removing_a_file_the_design_does_not_import_or_its_entry_does_nothing() {
    for file in ["scratch.ri", "main.ri"] {
        let design = Design::opened(&[
            ("main.ri", MAIN),
            ("helper.ri", HELPER),
            ("scratch.ri", BOLT),
        ]);

        assert_eq!(design.remove(file), Ok(()), "{file}");

        assert!(design.rig.observer.deltas().is_empty(), "{file}");
        design.assert_healthy();
    }
}
