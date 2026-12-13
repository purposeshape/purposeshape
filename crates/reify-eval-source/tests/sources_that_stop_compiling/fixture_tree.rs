//! A throwaway git repository of fixture sources, so a sweep's index listing
//! runs against real git in the gate without a tracked `.ri` fixture.

use reify_test_support::{TempDir, prefixed_tempdir};

/// A repository whose index tracks each `(repo-relative path, source)` pair.
/// No commit is made: `git ls-files` reads the index.
pub fn fixture_repo(files: &[(&str, String)]) -> TempDir {
    let dir = prefixed_tempdir("reify-sources-that-stop-compiling-");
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
