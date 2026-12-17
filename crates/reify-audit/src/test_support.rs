//! The working-tree fixture every detector's tests drive `check(...)` over.
//!
//! Gated behind `feature = "test-support"` exactly like [`MockGitOps`], which
//! the crate self-pulls in its own `[dev-dependencies]` so integration tests
//! see it. It names no detector module: a test hands [`RepoFixture::run`] the
//! detector entry it means to drive.

use crate::{AuditContext, MockGitOps, MockJCodemunchOps, TrackedFiles};
use std::path::{Component, Path};

/// A working tree at a borrowed `root`, the exact listing a detector is
/// handed, and the default process seams a context reads.
///
/// The fixture BORROWS its root rather than owning a `tempfile::TempDir`:
/// `tempfile` is a dev-dependency, and a `feature = "test-support"` item in the
/// library is compiled as an ordinary dependency (where dev-deps are not in
/// scope) when an integration test pulls the crate in. Each caller therefore
/// owns the tempdir and passes `tmp.path()`. That is also why the fixture reads
/// real files: the listing is the fixture's tracked set, but content comes from
/// the working tree (the `ptodo.rs::check` posture), so the missing-file and
/// non-UTF-8 fail-safe branches stay reachable rather than mocked away.
pub struct RepoFixture<'a> {
    root: &'a Path,
    tracked: Vec<String>,
    git: MockGitOps,
    jcodemunch: MockJCodemunchOps,
}

impl<'a> RepoFixture<'a> {
    /// Empty tree at `root`; the caller owns the `tempfile::TempDir`.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn new(root: &'a Path) -> Self {
        Self {
            root,
            tracked: Vec::new(),
            git: MockGitOps::new(),
            jcodemunch: MockJCodemunchOps::new(),
        }
    }

    /// Replace the default git seam: canned history, rename targets, injected
    /// failures.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn with_git(mut self, git: MockGitOps) -> Self {
        self.git = git;
        self
    }

    /// The git seam every [`context`](Self::context) borrows, for call
    /// counters such as `ls_files_calls()`.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn git(&self) -> &MockGitOps {
        &self.git
    }

    /// The tree root, for tests that assert on the tree itself.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn root(&self) -> &Path {
        self.root
    }

    /// Write `content` at `path` and track it.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn write(&mut self, path: &str, content: &str) -> &mut Self {
        self.write_bytes(path, content.as_bytes())
    }

    /// Write raw `bytes` at `path` and track it: the non-UTF-8 lane.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn write_bytes(&mut self, path: &str, bytes: &[u8]) -> &mut Self {
        self.put(path, bytes);
        self.tracked.push(path.to_string());
        self
    }

    /// Write `content` at `path` WITHOUT tracking it: a data file the census
    /// must be blind to (a planted manifest, a stray artifact).
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn write_untracked(&mut self, path: &str, content: &str) -> &mut Self {
        self.put(path, content.as_bytes());
        self
    }

    /// Track a path WITHOUT creating it: the listing/working-tree skew a
    /// mid-rebase or just-deleted file produces.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn track_only(&mut self, path: &str) -> &mut Self {
        self.tracked.push(path.to_string());
        self
    }

    /// The tracked listing, in the order the paths were tracked.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn listing(&self) -> TrackedFiles {
        TrackedFiles::new(self.tracked.clone()).expect(
            "a listing is never empty: track a file the detector ignores (e.g. README.md) to \
             model a census that reaches nothing",
        )
    }

    /// A context over this tree and its seams, for the caller to chain
    /// `with_status_source` / `with_tasks` / `targeting` / `at_time` onto.
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn context(&self) -> AuditContext<'_> {
        AuditContext::new(self.root, &self.git, &self.jcodemunch)
    }

    /// `detector` over the default [`context`](Self::context) and the
    /// [`listing`](Self::listing).
    // G-allow: test-support fixture (feature = "test-support"); not consumed in production builds
    pub fn run<R>(&self, detector: impl FnOnce(&AuditContext, &TrackedFiles) -> R) -> R {
        detector(&self.context(), &self.listing())
    }

    /// Write `bytes` at `path` under the root. A path that could leave the
    /// tree (absolute, or with a `..` component) panics instead: `Path::join`
    /// with an absolute path replaces the root, so the write would land
    /// outside the caller's tempdir.
    fn put(&self, path: &str, bytes: &[u8]) {
        let relative = Path::new(path);
        assert!(
            relative.is_relative()
                && relative
                    .components()
                    .all(|c| !matches!(c, Component::ParentDir)),
            "fixture path {path:?} must stay inside the tree: relative, with no `..` component"
        );
        let full = self.root.join(relative);
        std::fs::create_dir_all(full.parent().expect("parent")).expect("mkdir");
        std::fs::write(&full, bytes).expect("write");
    }
}
