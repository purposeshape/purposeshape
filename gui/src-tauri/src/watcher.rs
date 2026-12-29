// File watcher for .ri source files.
//
// Follows the files of one design, watching each directory that holds one of
// them, and invokes a callback with the changed file path. Debounces rapid
// filesystem events.
// No tauri dependency — fully testable as pure Rust.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::event::{ModifyKind, RenameMode};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// Debounce window for filesystem events.
const DEBOUNCE_DURATION: Duration = Duration::from_millis(100);

/// The files a design's watch follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedFiles {
    /// The design's entry file.
    pub entry: PathBuf,
    /// The files its imports come from, whether or not they exist
    /// ([`EngineSession::import_files`](crate::engine::EngineSession::import_files)).
    pub imports: Vec<PathBuf>,
}

impl WatchedFiles {
    /// The same files, each spelled as the watcher reports it.
    fn as_reported(&self) -> Self {
        Self {
            entry: reported_path(&self.entry),
            imports: self
                .imports
                .iter()
                .map(|file| reported_path(file))
                .collect(),
        }
    }

    fn contains(&self, file: &Path) -> bool {
        self.entry == file || self.imports.iter().any(|import| import == file)
    }
}

/// An event emitted by [`FileWatcher`] for each relevant filesystem change.
///
/// Which files the watcher follows restricts **only** `Changed` events —
/// `Removed` events are emitted for any `.ri` file in a watched directory.
/// This ensures that sibling scratch files (which DO exist as open tabs in the
/// frontend store) surface their removal even when the design does not import
/// them.
///
/// `Debug`, `Clone` and `PartialEq` are derived so tests can record, compare
/// and format delivered events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileEvent {
    /// A `.ri` file was created or modified.
    Changed(PathBuf),
    /// A `.ri` file of a watched directory was deleted, moved or renamed.
    Removed(PathBuf),
}

/// The kind of filesystem change recorded by [`Debouncer`] for a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeKind {
    /// The path was created or modified, or another file was renamed to it.
    Changed,
    /// The path was removed, or its file was renamed to another path.
    Removed,
}

impl ChangeKind {
    /// What an event of `kind` says happened to the path at `index` in its list
    /// of paths, or `None` for an event that changes no file.
    fn of_path(kind: &EventKind, index: usize) -> Option<Self> {
        match kind {
            EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                Some(Self::Removed)
            }
            // Names the old path first, then the new one.
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if index == 0 => {
                Some(Self::Removed)
            }
            EventKind::Create(_) | EventKind::Modify(_) => Some(Self::Changed),
            _ => None,
        }
    }
}

/// A pending (not-yet-emitted) change for a single path.
struct Pending {
    kind: ChangeKind,
    last_seen: Instant,
}

/// Pure, clock-injected trailing-edge debouncer with per-path coalescing.
///
/// Every [`record`](Debouncer::record) call for a path resets that path's
/// quiet window and overwrites its kind with the latest one observed. A
/// path only becomes ready — and is returned by
/// [`drain_ready`](Debouncer::drain_ready) — once `window` has elapsed
/// since its *last* record, so rapid bursts of events for the same path
/// (e.g. a non-atomic truncate-then-append write) coalesce into a single
/// emission carrying the most recent kind, fired after things go quiet.
///
/// All methods take an explicit `now: Instant` rather than reading the
/// clock themselves, so the trailing-edge + coalescing contract can be
/// pinned deterministically in tests with synthetic instants.
///
/// `record`, `drain_ready`, and `next_wait` all scan the full `pending` map
/// (O(n) per call). That's an accepted tradeoff, not an oversight: this
/// GUI watches one design's files (plus a handful of open scratch tabs), so
/// `pending` holds at most a few entries and a linear scan is simpler and
/// easier to reason about than a min-heap keyed by deadline. Revisit if
/// this is ever pointed at a directory with many concurrently-changing
/// `.ri` files.
pub(crate) struct Debouncer {
    window: Duration,
    pending: HashMap<PathBuf, Pending>,
}

impl Debouncer {
    /// Create a new debouncer with the given quiet-window duration.
    pub(crate) fn new(window: Duration) -> Self {
        Debouncer {
            window,
            pending: HashMap::new(),
        }
    }

    /// Record a filesystem change for `path` observed at `now`.
    ///
    /// Insert-or-update: this overwrites any existing pending entry for
    /// `path` with the new `kind` and resets its quiet window to start
    /// counting from `now`.
    pub(crate) fn record(&mut self, path: PathBuf, kind: ChangeKind, now: Instant) {
        self.pending.insert(path, Pending { kind, last_seen: now });
    }

    /// Remove and return every pending path whose quiet window has
    /// elapsed as of `now` (i.e. `now.duration_since(last_seen) >= window`).
    pub(crate) fn drain_ready(&mut self, now: Instant) -> Vec<(PathBuf, ChangeKind)> {
        // Single pass: `retain` visits each entry once and removes it
        // in-place, so a ready entry is neither re-hashed nor looked up a
        // second time (unlike a filter-then-remove-by-key two-pass).
        //
        // Each ready path is still `path.clone()`d below rather than moved
        // out, since `retain`'s closure only ever gets `&PathBuf` -- there's
        // no API to take ownership of a key while telling `retain` to drop
        // it. That's one small allocation per ready path, accepted given
        // `pending` holds at most a handful of entries for this GUI's
        // one-design (+ a few open scratch tabs) workload (see the
        // O(n)-scan tradeoff note on `Debouncer` above). If this is ever
        // pointed at a directory with many concurrently-ready paths, prefer
        // a two-step drain (collect ready keys first, then `remove` each to
        // move its `PathBuf` out) over this clone.
        let mut ready = Vec::new();
        let window = self.window;
        self.pending.retain(|path, pending| {
            if now.duration_since(pending.last_seen) >= window {
                ready.push((path.clone(), pending.kind));
                false
            } else {
                true
            }
        });
        ready
    }

    /// The smallest remaining time until some pending path becomes ready,
    /// or `None` if nothing is pending.
    ///
    /// Saturates to `Duration::ZERO` for a path that's already due (i.e.
    /// its window has already elapsed as of `now`).
    pub(crate) fn next_wait(&self, now: Instant) -> Option<Duration> {
        self.pending
            .values()
            .map(|p| {
                let elapsed = now.duration_since(p.last_seen);
                self.window.saturating_sub(elapsed)
            })
            .min()
    }
}

/// The time source a [`FileWatcher`]'s debounce window is measured against.
pub(crate) trait Clock: Send + Sync + 'static {
    fn now(&self) -> Instant;
}

/// The real clock, which every watcher built by [`FileWatcher::new`] runs on.
struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Reports the raw events of the directories it is told to watch to the
/// [`EventSink`] it was started with.
pub(crate) trait EventSource: Send + 'static {
    /// Report what happens to the files directly in `dir` from now on. Harmless
    /// when `dir` is watched already, and needed again once the directory that
    /// was watched under that name is gone, even if another has taken its place.
    fn watch(&mut self, dir: &Path) -> Result<(), String>;

    /// Stop reporting on `dir`.
    fn unwatch(&mut self, dir: &Path) -> Result<(), String>;
}

impl EventSource for RecommendedWatcher {
    fn watch(&mut self, dir: &Path) -> Result<(), String> {
        Watcher::watch(self, dir, RecursiveMode::NonRecursive)
            .map_err(|e| format!("Failed to watch directory: {}", e))
    }

    fn unwatch(&mut self, dir: &Path) -> Result<(), String> {
        Watcher::unwatch(self, dir).map_err(|e| format!("Failed to unwatch directory: {}", e))
    }
}

/// What a [`FileWatcher`] follows, as it reports it, shared with its
/// [`EventSink`]; `None` until it is told, when every `.ri` file is reported.
type Followed = Arc<Mutex<Option<WatchedFiles>>>;

/// Where a [`FileWatcher`]'s event source reports each raw event it sees.
pub(crate) struct EventSink {
    shared: Arc<(Mutex<Debouncer>, Condvar)>,
    clock: Arc<dyn Clock>,
    followed: Followed,
}

impl EventSink {
    /// Record each `.ri` path of `event` the watcher reports, stamped on the
    /// watcher's clock, and wake the worker that delivers it once it goes quiet.
    ///
    /// A change to a file that is not followed is dropped, but a removal never
    /// is (see [`FileEvent`]).
    pub(crate) fn observe(&self, event: Event) {
        for (index, path) in event.paths.into_iter().enumerate() {
            let Some(kind) = ChangeKind::of_path(&event.kind, index) else {
                continue;
            };

            // Filter to .ri files only
            if path.extension().is_none_or(|ext| ext != "ri") {
                continue;
            }

            if kind == ChangeKind::Changed && !self.follows(&path) {
                continue;
            }

            let (lock, cvar) = &*self.shared;
            // Recover from a poisoned mutex rather than propagating the
            // panic: `Debouncer`'s methods are simple and not expected to
            // panic, but if one ever did while holding this lock, letting
            // every subsequent `.lock()` here and in the worker panic too
            // would permanently and silently kill event delivery (the event
            // source would keep recording into the debouncer with no live
            // consumer left to drain it). `into_inner()` just recovers the
            // guard; the original panic still prints via the default panic
            // hook.
            lock.lock()
                .unwrap_or_else(|e| e.into_inner())
                .record(path, kind, self.clock.now());
            cvar.notify_one();
        }
    }

    fn follows(&self, file: &Path) -> bool {
        self.followed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(|files| files.contains(file))
    }
}

/// Delivers each change to a `.ri` file it follows to a callback, once that
/// change has gone quiet. [`FileWatcher::new`] sources the events from one
/// watch per directory that holds a followed file.
///
/// Events are trailing-edge debounced (see [`Debouncer`]) by a single
/// background worker thread that owns `callback`. `Drop` shuts that worker
/// down and joins it so no thread outlives the watcher.
pub struct FileWatcher {
    source: Box<dyn EventSource>,
    /// The directories [`follow`](FileWatcher::follow) had `source` watch
    /// last, of which any may have been removed since, its watch with it.
    directories: BTreeSet<PathBuf>,
    followed: Followed,
    worker: Option<JoinHandle<()>>,
    shared: Arc<(Mutex<Debouncer>, Condvar)>,
    shutdown: Arc<AtomicBool>,
}

impl FileWatcher {
    /// Create a FileWatcher that follows `files` (see
    /// [`follow`](FileWatcher::follow)), on the real clock. `callback` behaves
    /// as described on [`with_source`](FileWatcher::with_source).
    pub fn new<F>(files: &WatchedFiles, callback: F) -> Result<Self, String>
    where
        F: Fn(FileEvent) + Send + 'static,
    {
        let mut watcher = Self::with_source(start_notify, SystemClock, callback)?;
        watcher.follow(files)?;
        Ok(watcher)
    }

    /// Create a FileWatcher whose events come from the source `start_source`
    /// starts, timed by `clock`. It watches no directory, and drops no change
    /// it is told of, until [`follow`](FileWatcher::follow) says which files to
    /// report.
    ///
    /// `start_source` is handed the [`EventSink`] the source must report
    /// every raw event through, and returns the started source, which is kept
    /// alive until the watcher's worker has stopped. An error from it is
    /// returned before any worker thread exists.
    ///
    /// The `callback` is invoked with a [`FileEvent`] after filesystem
    /// events for a path go quiet for `DEBOUNCE_DURATION` (trailing-edge
    /// debounce), so a non-atomic write (e.g. truncate followed by a
    /// separate append) coalesces into a single callback firing that
    /// observes the final on-disk content rather than a transient partial
    /// buffer. This is a deliberate tradeoff: it adds a fixed
    /// ~`DEBOUNCE_DURATION` minimum latency to *every* change notification,
    /// including ordinary atomic saves that a leading-edge throttle would
    /// have fired instantly. For this GUI's live-reload use case that
    /// ~100ms delay is imperceptible next to the correctness win of never
    /// getting stuck on a partially-written file; a hybrid leading+trailing
    /// scheme (fire immediately, then also coalesce the tail) was considered
    /// and rejected to keep the debounce/coalescing contract in one
    /// deterministically-testable code path (see [`Debouncer`]).
    ///
    /// `callback` runs on a dedicated worker thread and **must not block
    /// for an unbounded time**: [`Drop`] joins that worker to shut it down
    /// cleanly, so a callback invocation that never returns will make
    /// dropping the `FileWatcher` hang indefinitely. A *panicking* callback
    /// is caught and logged rather than killing the worker (see the worker
    /// loop), so `callback` only needs to be non-blocking, not panic-free.
    pub(crate) fn with_source<S, F>(
        start_source: impl FnOnce(EventSink) -> Result<S, String>,
        clock: impl Clock,
        callback: F,
    ) -> Result<Self, String>
    where
        S: EventSource,
        F: Fn(FileEvent) + Send + 'static,
    {
        let shared: Arc<(Mutex<Debouncer>, Condvar)> = Arc::new((
            Mutex::new(Debouncer::new(DEBOUNCE_DURATION)),
            Condvar::new(),
        ));
        let shutdown = Arc::new(AtomicBool::new(false));
        let clock: Arc<dyn Clock> = Arc::new(clock);
        let followed = Followed::default();

        let source = start_source(EventSink {
            shared: shared.clone(),
            clock: clock.clone(),
            followed: followed.clone(),
        })?;

        let worker_shared = shared.clone();
        let worker_shutdown = shutdown.clone();
        let worker = std::thread::spawn(move || {
            let (lock, cvar) = &*worker_shared;
            // Poison-recovering lock, same rationale as `EventSink::observe`.
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if worker_shutdown.load(Ordering::SeqCst) {
                    return;
                }

                // Only the `callback` invocation further down is isolated
                // with `catch_unwind`. A hypothetical panic inside
                // `drain_ready`/`next_wait` here (or in the poison-recovery
                // closures used throughout this function) would NOT be
                // caught: it would unwind and terminate this worker thread,
                // and since nothing else drains the debouncer, every
                // subsequent event would silently stop being delivered
                // until `Drop` joins the dead thread and logs the failure.
                // This asymmetry is accepted rather than also wrapped,
                // because these are pure, simple operations over an
                // in-memory map with no I/O (see `Debouncer`'s doc comment)
                // -- unlike `callback`, which is arbitrary caller-provided
                // code and is explicitly isolated below because it can do
                // anything.
                let now = clock.now();
                let ready = guard.drain_ready(now);

                if ready.is_empty() {
                    guard = match guard.next_wait(now) {
                        Some(wait) => cvar
                            .wait_timeout(guard, wait)
                            .unwrap_or_else(|e| e.into_inner())
                            .0,
                        None => cvar.wait(guard).unwrap_or_else(|e| e.into_inner()),
                    };
                    continue;
                }

                // Release the lock before invoking the callback so a slow
                // or reentrant callback never blocks the event source from
                // recording new events.
                //
                // Note: `shutdown` is intentionally not re-checked here.
                // This batch was already returned by `drain_ready` above,
                // so every event in it is still delivered to `callback`
                // even if `Drop` concurrently requests shutdown while this
                // loop runs -- `shutdown` is only consulted at the top of
                // the loop, before the *next* `drain_ready` call. Only
                // entries that are still pending (not yet ready) at that
                // point are discarded on shutdown; anything already drained
                // into `ready` always fires.
                drop(guard);
                for (path, kind) in ready {
                    let file_event = match kind {
                        ChangeKind::Changed => FileEvent::Changed(path),
                        ChangeKind::Removed => FileEvent::Removed(path),
                    };
                    // Isolate a panicking callback: without this, a single
                    // bad event would unwind and terminate this worker
                    // thread, and since nothing else drains the debouncer,
                    // every future event would silently stop being
                    // delivered (the event source would keep recording
                    // into it with no consumer left).
                    if let Err(payload) =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            callback(file_event);
                        }))
                    {
                        let message = reify_core::panic_payload_to_string(payload.as_ref());
                        eprintln!("FileWatcher callback panicked (continuing to watch): {message}");
                    }
                }
                guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            }
        });

        Ok(FileWatcher {
            source: Box::new(source),
            directories: BTreeSet::new(),
            followed,
            worker: Some(worker),
            shared,
            shutdown,
        })
    }

    /// Follow `files` from now on, in place of the files followed so far.
    ///
    /// Changes already in their quiet window are still delivered. `files` are
    /// matched by full path, in the spelling [`reported_path`] gives them, and
    /// each directory that holds one of them is watched on its own, not its
    /// subdirectories.
    ///
    /// `Err` when the entry's directory cannot be watched. An import whose
    /// directory does not exist, or cannot be watched (reported on stderr),
    /// goes unwatched until a later call finds that it can be.
    pub(crate) fn follow(&mut self, files: &WatchedFiles) -> Result<(), String> {
        let files = files.as_reported();
        let entry_dir = files
            .entry
            .parent()
            .ok_or_else(|| format!("{} names no file in a directory", files.entry.display()))?;
        let import_dirs: BTreeSet<&Path> = files
            .imports
            .iter()
            .filter_map(|file| file.parent())
            .collect();
        // Set before any directory is watched, so no change to a file that is
        // not followed gets through, and released at once: `source` may answer
        // from the thread that reports its events, which takes this lock.
        *self.followed.lock().unwrap_or_else(PoisonError::into_inner) = Some(files.clone());

        // Every directory is watched each time, not only the new ones: one that
        // was removed and created again since the last call lost its watch, and
        // nothing about its path tells.
        self.source.watch(entry_dir)?;
        let mut watched = BTreeSet::from([entry_dir.to_path_buf()]);
        for dir in import_dirs {
            if !dir.is_dir() {
                continue;
            }
            match self.source.watch(dir) {
                Ok(()) => {
                    watched.insert(dir.to_path_buf());
                }
                Err(e) => eprintln!("Warning: not watching {} for changes: {e}", dir.display()),
            }
        }

        let previous = std::mem::replace(&mut self.directories, watched);
        for dir in previous.difference(&self.directories) {
            // An error means the source no longer watched it.
            let _ = self.source.unwatch(dir);
        }
        Ok(())
    }

    /// Whether `entry` is the entry of the files this watcher follows.
    fn follows_entry(&self, entry: &Path) -> bool {
        self.followed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|files| files.entry == reported_path(entry))
    }

    /// Test-only observability hook: the files this watcher follows, as it
    /// reports them, or `None` when it was not told yet.
    #[cfg(test)]
    pub(crate) fn followed_files(&self) -> Option<WatchedFiles> {
        self.followed.lock().unwrap().clone()
    }
}

/// The spelling the watcher reports changes to `file` under: its real path, or
/// its directory's when `file` does not exist, or `file` as given when neither
/// resolves.
pub(crate) fn reported_path(file: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(file) {
        return real;
    }
    match (file.parent().map(std::fs::canonicalize), file.file_name()) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => file.to_path_buf(),
    }
}

/// Start a notify watcher that reports every event it sees to `sink`. It
/// watches no directory yet.
fn start_notify(sink: EventSink) -> Result<RecommendedWatcher, String> {
    RecommendedWatcher::new(
        move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                sink.observe(event);
            }
        },
        Config::default(),
    )
    .map_err(|e| format!("Failed to create file watcher: {}", e))
}

/// Make `slot`'s watcher follow `files`.
///
/// The watcher in the slot is kept while the design's entry is the same, so a
/// change still in its quiet window is not lost. For another entry it is
/// replaced by a new one reporting to `on_event`, which discards such changes:
/// they belong to the design that is no longer open. When the new watcher
/// cannot start, the slot is left empty, so the previous design is not watched
/// either way.
pub fn repoint_watcher(
    slot: &Mutex<Option<FileWatcher>>,
    files: &WatchedFiles,
    on_event: impl Fn(FileEvent) + Send + 'static,
) -> Result<(), String> {
    let mut current = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(watcher) = current.as_mut()
        && watcher.follows_entry(&files.entry)
    {
        return watcher.follow(files);
    }
    match FileWatcher::new(files, on_event) {
        Ok(watcher) => {
            eprintln!("Watching {} for changes", files.entry.display());
            *current = Some(watcher);
            Ok(())
        }
        Err(error) => {
            *current = None;
            Err(error)
        }
    }
}

/// Stop the watcher in `slot`: no file is watched afterwards.
///
/// The watcher is taken out under the slot's lock and dropped after it is
/// released; dropping joins its worker, as [`FileWatcher`]'s `Drop` does.
pub fn stop_watcher(slot: &Mutex<Option<FileWatcher>>) {
    let stopped = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(stopped);
}

impl Drop for FileWatcher {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        // Set the shutdown flag while holding the same mutex the worker
        // checks it under, so a concurrent check-then-wait in the worker
        // can't race this store and go back to sleep with no one left to
        // wake it (a classic condvar lost-wakeup).
        {
            // Poison-recovering lock, same rationale as
            // `EventSink::observe`.
            let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            self.shutdown.store(true, Ordering::SeqCst);
        }
        cvar.notify_all();
        if let Some(handle) = self.worker.take()
            && handle.join().is_err()
        {
            // The worker wraps `callback` in `catch_unwind`, so it should
            // never itself panic -- but `drain_ready`/`next_wait` or the
            // poison-recovery path could in principle. Surface that rather
            // than swallowing it silently, mirroring the callback-panic
            // logging above.
            eprintln!("FileWatcher worker thread panicked during shutdown");
        }
    }
}
