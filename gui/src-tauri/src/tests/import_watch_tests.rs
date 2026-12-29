//! A change on disk to a module the open design imports: it recompiles the
//! design's entry, and it reaches that module's editor tab.
//!
//! Everything here goes through the queued requests the GUI submits, driven by
//! a [`ManualQueue`] on the test thread.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reify_constraints::SimpleConstraintChecker;
use reify_test_support::MockGeometryKernel;

use crate::commands::{disk_reload_edit, get_initial_state_impl, open_file_engine_impl};
use crate::engine::EngineSession;
use crate::tests::test_helpers::{ManualQueue, settled};
use crate::types::ValueData;

const MAIN: &str =
    "import helper\nstructure Top { sub h = Helper()\nparam top_size: Length = 10mm }\n";
const HELPER: &str = "pub structure Helper { param x: Length = 10mm }\n";
const HELPER_99: &str = "pub structure Helper { param x: Length = 99mm }\n";

const HELPER_X: &str = "Helper.x";
const TOP_SIZE: &str = "Top.top_size";

/// A design's files in a canonical directory of their own, an engine to open it
/// in, and the queue its requests run on.
struct Design {
    _dir: tempfile::TempDir,
    root: PathBuf,
    engine: Arc<Mutex<EngineSession>>,
    rig: ManualQueue,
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
        let ticket = self
            .rig
            .queue
            .submit(disk_reload_edit(Arc::clone(&self.engine), self.path(file)));
        self.rig.executor.run_pending();
        settled(ticket)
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
    assert!(!design.is_stale());
}
