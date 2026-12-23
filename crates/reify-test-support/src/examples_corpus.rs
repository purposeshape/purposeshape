//! Discovery of the workspace `examples/` corpus, shared by the test suites
//! that walk it.
//!
//! Four pieces, used together: [`examples_dir`], the absolute corpus root;
//! [`tracked_ri_files`] / [`tracked_ri_paths`], the sorted listing of every
//! `*.ri` file in git's index under a root; [`relative_to`] /
//! [`relative_to_examples_dir`], the forward-slash relative key that skip lists
//! and failure reports use; and [`filter_skipped_under`] / [`filter_skipped`],
//! which turn "discovered" into "exercised". The skip lists' dead-key check is
//! the sibling [`crate::skip_sets::missing_paths_under`]. [`tracked_fixture_repo`]
//! builds the throwaway index-tracked repositories the listing is tested over.
//!
//! Every function that pairs a walk root with a strip prefix takes that root
//! once, so the two are always the same spelling; the [`relative_to_examples_dir`]
//! and [`filter_skipped`] wrappers bind it to [`examples_dir`].
//!
//! The corpus is what git's index holds, not what the working tree holds, so
//! this module spawns `git` through `reify-git-env` (a `[dependencies]` entry
//! of this crate), and its listing requires a git checkout and `git` on `PATH`.
//! Every consumer reaches it as a dev-dependency, `crates/reify-audit`
//! included, so nothing here lands in a production build graph (see this
//! crate's `Cargo.toml`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::temp_dirs::{TempDir, prefixed_tempdir};

/// Absolute path to the workspace `examples/` directory.
///
/// Resolved at run time by [`crate::workspace_root::workspace_root`], whichever
/// crate calls it.
///
/// # The one definition of the lexical prefix
///
/// [`relative_to_examples_dir`] strips this path as a **lexical** prefix, so the
/// walk root and the strip prefix must both come from this one definition. A
/// caller re-spelling the path in its own crate can get a different byte
/// string for the same directory (`…/crates/reify-compiler/../../examples`), and
/// every `strip_prefix` against it panics. That is why this returns a `Path`
/// rather than exposing a `pub const &str` to copy.
///
/// # Deliberately not canonicalized
///
/// The returned path keeps the runtime root's spelling, so it lexically
/// prefixes every path [`tracked_ri_files`] builds from it. Canonicalizing one
/// side alone breaks that pairing; a test comparing this against a differently
/// spelled path to the same directory must canonicalize both sides.
pub fn examples_dir() -> &'static Path {
    static EXAMPLES_DIR: OnceLock<PathBuf> = OnceLock::new();
    EXAMPLES_DIR
        .get_or_init(|| crate::workspace_root::workspace_root().join("examples"))
        .as_path()
}

/// Strip the `root` prefix from `path` and return a portable,
/// forward-slash-separated relative path string.
///
/// With `root` = [`examples_dir`]:
/// - `<root>/bracket.ri`                   → `"bracket.ri"`
/// - `<root>/fields/composed_stiffness.ri` → `"fields/composed_stiffness.ri"`
///
/// This is the skip-list key and failure-report form, so same-basename files in
/// different subdirectories stay distinct, and it is the key form
/// [`crate::skip_sets::missing_paths_under`] expects (`root.join(rel)`).
///
/// `root` is a parameter so that the walk root and the stripped prefix can be
/// the same value over a hermetic fixture tree or a corpus sub-root such as
/// `examples/best_practices`. Whole-corpus callers use
/// [`relative_to_examples_dir`].
///
/// # Panics
///
/// If `path` does not begin with the **lexical** `root` prefix. Pass paths
/// produced by `tracked_ri_files(root)`; canonicalizing one side alone
/// resolves `..` components and breaks the pairing.
pub fn relative_to(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or_else(|e| {
        panic!(
            "reify_test_support::examples_corpus: '{}' is not under the corpus root '{}': {}",
            path.display(),
            root.display(),
            e
        )
    });
    rel.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

/// [`relative_to`] bound to [`examples_dir`]: the workspace-corpus key form.
///
/// Binding the root here, rather than having each call site spell
/// `examples_dir()`, is what keeps every whole-corpus caller's strip prefix
/// identical to its walk root.
///
/// # Panics
///
/// Via [`relative_to`], if `path` was neither produced by
/// `tracked_ri_files(examples_dir())` nor built by joining onto
/// `examples_dir()`.
pub fn relative_to_examples_dir(path: &Path) -> String {
    relative_to(examples_dir(), path)
}

/// Every `*.ri` file in git's INDEX under `dir`, as sorted forward-slash keys
/// relative to `dir`: the one definition of "the `.ri` corpus" under a root.
///
/// One `git -C <dir> ls-files -z -- '*.ri'`, built through
/// [`reify_git_env::command`] so an ambient `GIT_DIR` / `GIT_INDEX_FILE` /
/// `GIT_WORK_TREE` cannot point it at another repository.
///
/// # Contracts callers may rely on
///
/// - **Membership is git's index.** A staged-but-uncommitted file counts; an
///   untracked or gitignored one never does, so a scratch design mid-authoring
///   or a fixture an aborted run left behind cannot turn a gate red. Callers
///   still read each file's CONTENT from the working tree, and a tracked file
///   deleted from disk but not staged stays listed, surfacing as the reading
///   gate's own read error.
/// - **Keys are relative to `dir`**, which need not be the repository's top
///   level, and use forward slashes whatever the platform. Only paths under
///   `dir` are listed. A directory whose name ends in `.ri` contributes the
///   files inside it, never itself.
/// - **Sorted by key and deduplicated**, so an unmerged path, which the index
///   holds once per conflict stage, is listed once.
///
/// # Panics
///
/// If git cannot be spawned, exits non-zero (a `dir` that does not exist or
/// lies outside any repository), or prints non-UTF-8 output. The message names
/// `dir`, the exit status and git's stderr. It never degrades to an empty
/// listing or a filesystem walk: the first would make every gate built on it
/// vacuous, the second would put the working tree back into the verdict.
pub fn tracked_ri_paths(dir: &Path) -> Vec<String> {
    let output = reify_git_env::command(dir)
        .args(["ls-files", "-z", "--", "*.ri"])
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "reify_test_support::examples_corpus: cannot run `git ls-files` under '{}': {e}",
                dir.display()
            )
        });
    assert!(
        output.status.success(),
        "reify_test_support::examples_corpus: `git ls-files` failed under '{}' ({}): {}",
        dir.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let listing = String::from_utf8(output.stdout).unwrap_or_else(|e| {
        panic!(
            "reify_test_support::examples_corpus: `git ls-files` under '{}' printed non-UTF-8 \
             output: {e}",
            dir.display()
        )
    });
    let mut keys: Vec<String> = listing
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// [`tracked_ri_paths`] joined onto `dir`: every indexed `*.ri` file under
/// `dir` as a path, with all of [`tracked_ri_paths`]' contracts.
///
/// Whole-corpus callers pass [`examples_dir`]; the root is a parameter so the
/// listing is testable against a fixture repository and usable over other
/// corpus roots (`prj/`, `designs/`, a crate's `tests/fixtures/`).
///
/// - **Index-aligned with [`tracked_ri_paths`]**: element `i` is
///   `dir.join(&tracked_ri_paths(dir)[i])`, in the same (key) order, never
///   re-sorted by path components.
/// - **Uncanonicalized**, built by joining onto `dir`, so each path is a valid
///   input to [`relative_to`] and [`filter_skipped_under`] with that same `dir`.
///
/// # Panics
///
/// Via [`tracked_ri_paths`], if git cannot list `dir`.
pub fn tracked_ri_files(dir: &Path) -> Vec<PathBuf> {
    tracked_ri_paths(dir)
        .iter()
        .map(|rel| dir.join(rel))
        .collect()
}

/// The subset of `paths` whose [`relative_to`]-against-`root` key is not in
/// `skip_keys`, each paired with that key.
///
/// The single definition of a suite's skip-list-filtered "exercised" set: its
/// corpus-walking tests and its discovery-floor ratchets all call this, so they
/// cannot disagree about what was exercised.
///
/// # Contracts callers may rely on
///
/// - **Input order is preserved**, so a [`tracked_ri_files`] result stays
///   sorted by key.
/// - **The relative key is computed once, here**, and returned, so callers
///   cannot compute it differently.
/// - **A skip key naming no path in `paths` is silently inert.** Detecting such
///   a dead key is [`crate::skip_sets::missing_paths_under`]'s job.
/// - **`root` must be the root `paths` were listed from** (see [`relative_to`]).
///   Whole-corpus callers use [`filter_skipped`].
///
/// # Skip lists of any arity
///
/// Skip lists carry per-entry metadata of differing shape, so this takes a
/// plain iterator of keys and each caller projects its own tuple away at the
/// call boundary — `SKIP_SET.iter().map(|(name, _)| *name)` — which keeps every
/// skip list private to its own crate. `skip_keys` has its own lifetime so that
/// a borrow of a `'static` SKIP_SET need not be tied to the `paths` borrow.
///
/// # Panics
///
/// Via [`relative_to`], if any path is not lexically rooted under `root`.
pub fn filter_skipped_under<'p, 'k>(
    root: &Path,
    paths: &'p [PathBuf],
    skip_keys: impl IntoIterator<Item = &'k str>,
) -> Vec<(&'p PathBuf, String)> {
    let skip: HashSet<&str> = skip_keys.into_iter().collect();
    paths
        .iter()
        .filter_map(|p| {
            let rel = relative_to(root, p);
            if skip.contains(rel.as_str()) {
                None
            } else {
                Some((p, rel))
            }
        })
        .collect()
}

/// [`filter_skipped_under`] bound to [`examples_dir`]: the workspace-corpus
/// "exercised" set, with all of [`filter_skipped_under`]'s contracts.
///
/// # Panics
///
/// Via [`filter_skipped_under`], if any path is not lexically rooted under
/// [`examples_dir`].
pub fn filter_skipped<'p, 'k>(
    paths: &'p [PathBuf],
    skip_keys: impl IntoIterator<Item = &'k str>,
) -> Vec<(&'p PathBuf, String)> {
    filter_skipped_under(examples_dir(), paths, skip_keys)
}

/// A throwaway git repository whose index tracks each `(repo-relative path,
/// source)` pair. No commit is made: `git ls-files` reads the index.
pub fn tracked_fixture_repo(files: &[(&str, &str)]) -> TempDir {
    let dir = prefixed_tempdir("reify-tracked-corpus-fixture-");
    for (rel, source) in files {
        let path = dir.path().join(rel);
        let parent = path.parent().expect("a repo-relative path has a parent");
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("cannot create {}: {e}", parent.display()));
        std::fs::write(&path, source)
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    }
    for args in [&["init", "-q"][..], &["add", "--", "."][..]] {
        let output = reify_git_env::command(dir.path())
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("cannot run `git {}`: {e}", args.join(" ")));
        assert!(
            output.status.success(),
            "`git {}` failed in {} ({}): {}",
            args.join(" "),
            dir.path().display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    dir
}

#[cfg(test)]
mod tests {
    /// `examples_dir` names the real workspace `examples/` directory.
    ///
    /// Pins the load-bearing premise that [`crate::workspace_root`] lands on
    /// the repo root: the final component is `examples`, it is a
    /// directory that actually exists on disk, and its parent is a repo root
    /// (it contains `crates/`). A crate relocation or workspace re-layout that
    /// silently changed this crate's depth would fail here.
    ///
    /// Deliberately does NOT pin a corpus file count — that is each consuming
    /// suite's own discovery-floor ratchet, not this crate's business.
    #[test]
    fn examples_dir_resolves_to_the_workspace_examples_directory() {
        let dir = super::examples_dir();

        assert_eq!(
            dir.file_name().and_then(|n| n.to_str()),
            Some("examples"),
            "expected the final component to be 'examples'; got {}",
            dir.display()
        );
        assert!(
            dir.is_dir(),
            "expected {} to be an existing directory — if this crate moved, \
             crate::workspace_root's ROOT_MARKER needs updating, not this test",
            dir.display()
        );

        let repo_root = dir
            .parent()
            .expect("<repo>/examples has a parent (the repo root)");
        assert!(
            repo_root.join("crates").is_dir(),
            "expected examples_dir()'s parent ({}) to be the repo root, i.e. to contain a \
             'crates' directory",
            repo_root.display()
        );
    }

    #[test]
    fn examples_dir_follows_the_runtime_workspace_root_child() {
        crate::workspace_root::reexec::in_child(|root| {
            assert_eq!(super::examples_dir(), root.join("examples"));
        });
    }

    /// Re-execs with the runtime `CARGO_MANIFEST_DIR` inside a fixture tree:
    /// in a normal build the compile-time and runtime trees coincide, so only
    /// a different runtime tree can tell them apart. `examples_dir` is a pure
    /// path join, so the fixture needs no `examples/` directory.
    #[test]
    fn examples_dir_follows_the_runtime_workspace_root() {
        use crate::workspace_root::reexec::{Launch, fixture_workspace, run_child};

        let fixture = fixture_workspace("examples-corpus-runtime-root-");
        run_child(
            "examples_corpus::tests::examples_dir_follows_the_runtime_workspace_root_child",
            fixture.path(),
            Launch::ManifestDirEnv,
        );
    }

    /// `relative_to_examples_dir` produces the canonical skip-list key form for
    /// both top-level and nested paths.
    ///
    /// Pure lexical string work — the fixtures are constructed by `join`ing
    /// onto `examples_dir()` and need not exist on disk.
    #[test]
    fn relative_to_examples_dir_strips_prefix_for_top_level_and_nested_paths() {
        let top_level = super::examples_dir().join("bracket.ri");
        let nested = super::examples_dir().join("fields/composed_stiffness.ri");

        assert_eq!(super::relative_to_examples_dir(&top_level), "bracket.ri");
        assert_eq!(
            super::relative_to_examples_dir(&nested),
            "fields/composed_stiffness.ri"
        );

        // The key is a plain relative path with no leading separator, so it
        // joins back onto the corpus root cleanly.
        let rel = super::relative_to_examples_dir(&nested);
        assert_eq!(
            super::examples_dir().join(&rel),
            nested,
            "expected the relative key to round-trip back onto examples_dir()"
        );
    }

    /// Over the LIVE corpus, every path `tracked_ri_files(examples_dir())`
    /// returns is accepted by `relative_to_examples_dir`, and its key joins back
    /// onto `examples_dir()` to reproduce the path.
    ///
    /// The fixture tests below pin the listing and the key against repositories
    /// this suite controls; this pins that the real corpus root and the real
    /// listing still pair lexically — a listing that started canonicalizing, or
    /// a root spelled two ways, would panic or fail the join here. The non-empty
    /// check keeps the loop from passing vacuously.
    #[test]
    fn relative_to_examples_dir_round_trips_every_discovered_corpus_path() {
        let paths = super::tracked_ri_files(super::examples_dir());
        assert!(
            !paths.is_empty(),
            "expected the live corpus at {} to hold at least one .ri file",
            super::examples_dir().display()
        );

        for path in paths {
            let rel = super::relative_to_examples_dir(&path);
            assert_eq!(
                super::examples_dir().join(&rel),
                path,
                "round-trip failed: examples_dir().join({rel:?}) != original {path:?}"
            );
        }
    }
    /// relative_to_examples_dir: an off-corpus path fails LOUDLY.
    ///
    /// The key-side counterpart of `tracked_ri_paths`' fail-loud contract (see
    /// `a_root_git_cannot_list_panics_naming_the_root_and_gits_stderr`). A path
    /// not lexically rooted under `examples_dir()` has no relative key, and the
    /// contract is to panic naming both paths rather than to invent one — a
    /// silently-wrong key would miss its skip-list entry and be reported under
    /// a name that joins back onto nothing.
    #[test]
    #[should_panic(expected = "is not under the corpus root")]
    fn relative_to_examples_dir_panics_on_a_path_outside_the_corpus() {
        let _ = super::relative_to_examples_dir(std::path::Path::new("/tmp/elsewhere/x.ri"));
    }

    // ─── filter_skipped contract ──────────────────────────────────────────

    /// A corpus root that is deliberately NOT `examples_dir()`.
    ///
    /// Filtering is pure lexical key comparison, so these fixtures need not
    /// exist on disk — but rooting them somewhere other than the live corpus is
    /// what proves `filter_skipped_under`/`relative_to` really are
    /// root-parameterized rather than quietly pinned to the workspace corpus.
    fn fixture_root() -> &'static std::path::Path {
        std::path::Path::new("/fixture-corpus")
    }

    /// filter_skipped_under: exactly the skipped keys are dropped, the rest come
    /// back in input order paired with their relative key.
    ///
    /// Rooted at [`fixture_root`], not the live corpus. Paths are ordered
    /// skipped/kept/skipped/kept so neither a short-circuit on the first skip
    /// nor an off-by-one can pass, and the keys mix a top-level entry with
    /// nested forward-slash ones (the real skip-list key shape).
    ///
    /// Also pins that a skip key naming a path NOT in `paths` is silently inert:
    /// it filters nothing and is not an error. Detecting such a dead key is
    /// [`crate::skip_sets::missing_paths_under`]'s job, not this one — duplicating
    /// it here would give two guards one contract.
    #[test]
    fn filter_skipped_drops_exactly_the_skipped_keys_and_preserves_order() {
        let paths = vec![
            fixture_root().join("auto/skipped_top.ri"),
            fixture_root().join("kept_top.ri"),
            fixture_root().join("fields/skipped_nested.ri"),
            fixture_root().join("fields/kept_nested.ri"),
        ];

        let kept = super::filter_skipped_under(
            fixture_root(),
            &paths,
            [
                "auto/skipped_top.ri",
                "fields/skipped_nested.ri",
                "never/appears/in/paths.ri",
            ],
        );

        assert_eq!(
            kept,
            vec![
                (&paths[1], "kept_top.ri".to_string()),
                (&paths[3], "fields/kept_nested.ri".to_string()),
            ],
            "expected exactly the two unskipped paths, in input order, each paired with its \
             precomputed relative key — and the dead skip key 'never/appears/in/paths.ri' to \
             be silently inert; got {kept:?}"
        );
    }

    /// filter_skipped_under: the same logical skip list projected out of a
    /// 2-tuple and out of a 3-tuple yields identical results.
    ///
    /// This is the behaviour that lets ONE implementation serve skip lists of
    /// differing arity in different crates — reify-compiler's
    /// `&[(&str, &str)]` and reify-eval's `&[(&str, SkipKind, &str)]` — while
    /// each stays private to its own crate. It mirrors the "# Arity is the
    /// caller's problem" contract of `skip_sets.rs`'s `missing_paths_under`.
    #[test]
    fn filter_skipped_is_agnostic_to_the_callers_skip_set_arity() {
        let paths = vec![
            fixture_root().join("skipped.ri"),
            fixture_root().join("auto/kept.ri"),
        ];

        // Stand-ins for the two real SKIP_SET shapes; the `u8` stands in for
        // reify-eval's `SkipKind`.
        let two_tuple: &[(&str, &str)] = &[("skipped.ri", "why it is skipped")];
        let three_tuple: &[(&str, u8, &str)] = &[("skipped.ri", 7, "why it is skipped")];

        let from_two =
            super::filter_skipped_under(fixture_root(), &paths, two_tuple.iter().map(|(k, _)| *k));
        let from_three = super::filter_skipped_under(
            fixture_root(),
            &paths,
            three_tuple.iter().map(|(k, _, _)| *k),
        );

        assert_eq!(
            from_two,
            vec![(&paths[1], "auto/kept.ri".to_string())],
            "expected the 2-tuple projection to drop exactly the skipped path; got {from_two:?}"
        );
        assert_eq!(
            from_two, from_three,
            "expected the same logical skip list to produce identical results whether the \
             caller projects it out of a 2-tuple or a 3-tuple — that agnosticism is what lets \
             one implementation serve both crates' SKIP_SETs; got {from_two:?} vs {from_three:?}"
        );
    }

    /// filter_skipped: an empty skip iterator keeps every input path, so a suite
    /// with no skips still gets the (path, key) pairing this returns rather than
    /// having to special-case the empty list.
    ///
    /// Deliberately the one test on the `examples_dir()`-bound WRAPPER rather
    /// than on `filter_skipped_under`: it is what pins that the wrapper passes
    /// the workspace corpus root through, which the fixture-rooted tests above
    /// cannot see.
    #[test]
    fn filter_skipped_with_an_empty_skip_list_keeps_every_path() {
        let paths = vec![
            super::examples_dir().join("a.ri"),
            super::examples_dir().join("nested/b.ri"),
        ];
        let empty: [&str; 0] = [];

        let kept = super::filter_skipped(&paths, empty);

        assert_eq!(
            kept,
            vec![
                (&paths[0], "a.ri".to_string()),
                (&paths[1], "nested/b.ri".to_string()),
            ],
            "expected an empty skip list to keep every path, still paired with its relative \
             key; got {kept:?}"
        );
    }

    /// The listing and the filter compose over one fixture repository, end to
    /// end.
    ///
    /// This is the composition the root parameters exist for: a
    /// `tracked_ri_files(root)` result skip-filtered against that same `root`,
    /// over a repository whose exact index this test controls.
    #[test]
    fn listed_paths_can_be_skip_filtered_against_the_root_they_were_listed_from() {
        let repo = super::tracked_fixture_repo(&[
            ("kept.ri", ""),
            ("sub/skipped.ri", ""),
            ("sub/kept_nested.ri", ""),
        ]);
        let root = repo.path();

        let listed = super::tracked_ri_files(root);
        let exercised = super::filter_skipped_under(root, &listed, ["sub/skipped.ri"]);

        let keys: Vec<&str> = exercised.iter().map(|(_, rel)| rel.as_str()).collect();
        assert_eq!(
            keys,
            vec!["kept.ri", "sub/kept_nested.ri"],
            "expected the listing's own output to feed straight into the filter over the same \
             root, with `sub/skipped.ri` dropped by its relative key; got {keys:?}"
        );
        assert!(
            exercised.iter().all(|(path, _)| path.starts_with(root)),
            "expected the returned paths to be the listed ones, still rooted at {}",
            root.display()
        );
    }
    // ─── tracked_ri_paths / tracked_ri_files contract ─────────────────────

    /// Run `git <args>` in `repo` through the sanitized constructor, feeding
    /// `stdin`, and return its stdout; panics naming the command on failure.
    fn git_in(repo: &std::path::Path, args: &[&str], stdin: &str) -> String {
        use std::io::Write;
        use std::process::Stdio;

        let mut child = reify_git_env::command(repo)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot run `git {}`: {e}", args.join(" ")));
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(stdin.as_bytes())
            .unwrap_or_else(|e| panic!("cannot write stdin of `git {}`: {e}", args.join(" ")));
        let output = child
            .wait_with_output()
            .unwrap_or_else(|e| panic!("cannot wait for `git {}`: {e}", args.join(" ")));
        assert!(
            output.status.success(),
            "`git {}` failed in {} ({}): {}",
            args.join(" "),
            repo.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("git output is UTF-8")
    }

    /// Write `contents` to `dir.join(rel)` WITHOUT staging it.
    fn write_untracked(dir: &std::path::Path, rel: &str, contents: &str) {
        let path = dir.join(rel);
        std::fs::write(&path, contents)
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    }

    /// The fixture shape (a) and (b) share: a `corpus/` root whose index
    /// tracks three `.ri` files at differing depths, a non-`.ri` sibling and a
    /// `.ri`-named DIRECTORY holding a `.ri` file, beside a tracked `.ri`
    /// OUTSIDE the root. Then, in the working tree only: an untracked
    /// `scratch.ri` and a `.gitignore`d `ignored.ri`.
    fn corpus_fixture_with_untracked_and_ignored_ri() -> crate::temp_dirs::TempDir {
        // Listed in an order that differs from the sorted order.
        let repo = super::tracked_fixture_repo(&[
            ("corpus/zebra.ri", ""),
            ("corpus/sub/deep/nested.ri", ""),
            ("corpus/alpha.ri", ""),
            ("corpus/notes.md", ""),
            ("corpus/looks_like_a_file.ri/inner.ri", ""),
            ("outside.ri", ""),
        ]);
        let corpus = repo.path().join("corpus");
        write_untracked(&corpus, "scratch.ri", "");
        write_untracked(&corpus, ".gitignore", "ignored.ri\n");
        write_untracked(&corpus, "ignored.ri", "");
        repo
    }

    /// tracked_ri_files: exactly the INDEXED `.ri` files under the root come
    /// back, sorted, and nothing the working tree holds beyond them.
    ///
    /// `scratch.ri` is the untracked-design case (a `clamp.ri` an agent is
    /// mid-way through authoring), `ignored.ri` the gitignored one; neither is
    /// corpus. `notes.md` is filtered by the pathspec, `outside.ri` by the root,
    /// and the `.ri`-named DIRECTORY contributes only the file inside it. The
    /// comparison is made WITHOUT re-sorting, and the two views must be
    /// index-aligned.
    #[test]
    fn tracked_ri_files_lists_the_indexed_ri_files_under_the_root_and_nothing_untracked_or_ignored()
    {
        let repo = corpus_fixture_with_untracked_and_ignored_ri();
        let dir = repo.path().join("corpus");

        let files = super::tracked_ri_files(&dir);
        assert_eq!(
            files,
            vec![
                dir.join("alpha.ri"),
                dir.join("looks_like_a_file.ri/inner.ri"),
                dir.join("sub/deep/nested.ri"),
                dir.join("zebra.ri"),
            ],
            "expected exactly the four indexed `.ri` files under the root, sorted and compared \
             without re-sorting: the untracked scratch.ri, the ignored ignored.ri, notes.md and \
             the out-of-root outside.ri must all be absent; got {files:?}"
        );

        let paths = super::tracked_ri_paths(&dir);
        assert_eq!(
            paths,
            [
                "alpha.ri",
                "looks_like_a_file.ri/inner.ri",
                "sub/deep/nested.ri",
                "zebra.ri",
            ],
            "expected forward-slash keys relative to the root, not to the repository top level"
        );
        assert_eq!(files.len(), paths.len(), "the two views have one length");
        for (file, path) in files.iter().zip(&paths) {
            assert_eq!(
                *file,
                dir.join(path),
                "tracked_ri_files must be tracked_ri_paths joined onto the root, index-aligned"
            );
        }
    }

    /// Staging is what admits a file: the same untracked `scratch.ri` joins
    /// the listing once `git add` puts it in the index, with no commit.
    #[test]
    fn staging_an_untracked_ri_file_admits_it() {
        let repo = corpus_fixture_with_untracked_and_ignored_ri();
        let dir = repo.path().join("corpus");

        let before = super::tracked_ri_paths(&dir);
        assert!(
            !before.iter().any(|p| p == "scratch.ri"),
            "an untracked scratch.ri must not be listed before it is staged; got {before:?}"
        );

        git_in(repo.path(), &["add", "--", "corpus/scratch.ri"], "");

        let after = super::tracked_ri_paths(&dir);
        assert!(
            after.iter().any(|p| p == "scratch.ri"),
            "a staged (uncommitted) scratch.ri must be listed; got {after:?}"
        );
    }

    /// An unmerged path sits in the index at stages 1, 2 and 3, and plain
    /// `git ls-files` prints it once per stage. The listing names it once.
    #[test]
    fn an_unmerged_path_is_listed_once() {
        let repo = super::tracked_fixture_repo(&[("corpus/kept.ri", "")]);
        let blob = git_in(repo.path(), &["hash-object", "-w", "--stdin"], "");
        let blob = blob.trim();
        let index_info: String = (1..=3)
            .map(|stage| format!("100644 {blob} {stage}\tcorpus/conflicted.ri\n"))
            .collect();
        git_in(repo.path(), &["update-index", "--index-info"], &index_info);

        let paths = super::tracked_ri_paths(&repo.path().join("corpus"));
        assert_eq!(
            paths,
            ["conflicted.ri", "kept.ri"],
            "an unmerged path must be listed exactly once, not once per stage"
        );
    }

    /// A root whose index holds no `.ri` yields an empty `Vec` rather than
    /// panicking, so a gate whose corpus is momentarily empty fails on its own
    /// countable discovery floor, not on the listing.
    #[test]
    fn a_root_with_no_indexed_ri_yields_an_empty_vec() {
        let repo = super::tracked_fixture_repo(&[("corpus/notes.md", "")]);
        let dir = repo.path().join("corpus");
        write_untracked(&dir, "scratch.ri", "");

        let files = super::tracked_ri_files(&dir);
        assert!(
            files.is_empty(),
            "expected a root holding only an untracked .ri to list nothing; got {files:?}"
        );
    }

    /// A root git cannot list fails LOUDLY, naming the root and git's own
    /// stderr, rather than degrading to an empty listing (which would make
    /// every gate built on it vacuous) or to a filesystem walk.
    ///
    /// A never-created path rather than a non-repository temp dir, because
    /// `TMPDIR` may itself sit inside some git checkout.
    #[test]
    fn a_root_git_cannot_list_panics_naming_the_root_and_gits_stderr() {
        let guard = crate::temp_dirs::prefixed_tempdir("reify-tracked-ri-missing-root-");
        let missing = guard.path().join("never-created");

        let message = crate::panic_capture::panic_message_of(|| super::tracked_ri_files(&missing));
        assert!(
            message.contains(&missing.display().to_string()),
            "the panic must name the root it could not list; got {message:?}"
        );
        assert!(
            message.contains("cannot change to"),
            "the panic must carry git's own stderr; got {message:?}"
        );
    }
}
