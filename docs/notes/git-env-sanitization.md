# Git environment sanitization: why every repo-targeting git call goes through reify-git-env

`crates/reify-git-env` is the workspace's one constructor (`reify_git_env::command`) and one
sanitizer (`reify_git_env::sanitize`) for git invocations that target a specific repository.
This note holds the rationale and the enforcement story; the crate doc keeps only the rule and
a pointer here.

## The failure mode

Git exports `GIT_DIR`, `GIT_WORK_TREE` and `GIT_INDEX_FILE` into a hook's entire process tree,
and those override an explicit `-C <root>`. For `git commit --only`, `GIT_INDEX_FILE` names a
*temporary* index built for that commit. So under `hooks/pre-commit` -> `hooks/project-checks`
-> `scripts/verify.sh` -> the workspace test run, an unsanitized `git -C <tempdir> add .` writes
the PARENT repository's temporary index instead of the tempdir's, and an unsanitized
`git -C <tempdir> ls-files` reads that parent index. The result is a wrong file set, not an
error.

Both observed signatures came from this:

- a divergent PTODO finding set (exit `Some(1)` where `Some(2)` was expected) from
  `reify-audit`'s production reader path;
- `git ["add", "."] exited Some(128)` from a fixture helper colliding with the parent
  repository's `index.lock`.

The redirect vars do not make git *fail*: they make it silently operate on a different
repository. That asymmetry is why there is one shared definition rather than a per-site
precaution.

## Measured

An ambient redirect var beats BOTH the cwd and an explicit `-C`:
`GIT_DIR=/tmp/gwt_a/.git GIT_WORK_TREE=/tmp/gwt_a git -C /tmp/gwt_b rev-parse --show-toplevel`
prints `/tmp/gwt_a`; dropping the two vars prints `/tmp/gwt_b`.

The crate's test `sanitize_makes_dash_c_authoritative_against_real_git` re-checks both halves
against real git on every run, rather than resting on this paragraph:

- **HAZARD**: with the hook's exported vars present, `git -C <root> rev-parse --show-toplevel`
  reports the DECOY, not `<root>`. If this half ever stops holding, git's behaviour changed and
  the crate's reason to exist should be re-examined, not patched.
- **FIX**: applying the same vars and THEN `sanitize` reports `<root>`.

Both halves hand-roll `-C` rather than calling `command`: the poison must land in a controlled
order relative to sanitizing, and `command` sanitizes first, so a later `.env(..)` would
re-poison it.

Setting the vars via `.env(..)` and then sanitizing is a faithful stand-in for an ambient
environment, not a weaker one. `std` records `env_remove` as a `(key, None)` entry in the
command's env map, and builds the child environment by applying those entries over the
inherited `env::vars_os()`. A `None` entry deletes an inherited value by exactly the same
mechanism it deletes an explicitly set one. The poison reaches the CHILD only: the test never
touches its own process environment, because `std::env::set_var` is process-global and would
race sibling tests under `cargo test`'s thread-per-test model.

## Warm-lane topology

Under this project's warm-lane topology the ambient case is routine, not hypothetical: tests
execute inside `worktrees/_lane-NN` while a hook environment may name a different checkout
entirely. The blast radius is whatever the caller does to the wrong repository. For a spawned
script whose first action is `REPO_ROOT="$(git rev-parse --show-toplevel)"`, that is an audit
silently enumerating the wrong tree rather than erroring.

## The rule

**Every git invocation that targets a specific repository is built through
`reify_git_env::command`**, so that `-C <root>` is authoritative regardless of an ambient
environment. That covers production and test code alike: a fixture helper that shells
`git init` into a tempdir is exactly as vulnerable as a shipped binary.

A shape other than `git -C <root>` routes through `reify_git_env::sanitize` directly, the same
single sanitizer `command` applies. That covers a `current_dir` invocation, and a spawn of a
program that runs git internally, where `-C <root>` is not the right shape.

**Carve-out.** A bare `git --version` availability probe opens no repository, so no redirect
var can reach it. That is the only exemption, and it rests on git's own semantics rather than on
how a command happens to be used today. Anything carrying `-C`, a repository path, or an
implicit cwd repository is NOT exempt, including a `Command` that nothing currently spawns.
"It is only read back through `get_envs()`" stops being true the day someone appends a
`.status()`, so it is not a line worth drawing.

**Hazard-test exception.** The workspace's one deliberate breach is the HAZARD half of the
crate's real-git test above, which stays unsanitized precisely to demonstrate that an ambient
redirect var still overrides `-C`. It is a premise check rather than a call site, and would have
no teeth sanitized.

## How the rule is enforced

Two shapes reach git, and each has its own check.

- **Direct invocations** are held by two rows of `tests/infra/adoption-ratchet.manifest`,
  `raw-git-command-crates` (`crates/**/*.rs`) and `raw-git-command-gui`
  (`gui/src-tauri/src/**/*.rs`), run by `tests/infra/test_infra_adoption_ratchet.sh`. Each
  counts raw `Command::new("git")` code lines against a measured ceiling. A line under the
  ceiling is one of three shapes: reify-git-env's own constructor and tests (the hazard demo
  included), a bare `git --version` probe, or a builder that calls `sanitize` before it spawns.
  A new raw line reds the row; route it through `command` instead, or, if it is genuinely one of
  those shapes, raise the ceiling in the same change and say which.
- **Spawns of a program that runs git internally** (the shape of reify-test-support's
  orphan-audit spawn) are invisible to that grep, so they still need a sweep when one is added:
  find the spawn and check it calls `sanitize`. The bash side of the workspace has its own
  mirror, `scripts/lib_git_env_scrub.sh`, held equal to `REPO_REDIRECT_VARS` by
  `tests/infra/test_infra_git_env_isolation.sh`.

Re-run a sweep when adding a call site rather than trusting a list here: an enumerated census of
call sites in a doc rots the moment one is renamed, and silently reads as authoritative while it
does.

## Why an enumerated set, not a wholesale `GIT_*` clear

`REPO_REDIRECT_VARS` has a crisp defining criterion: these are exactly the vars that answer
*"which repository am I operating on"*, the question `-C <root>` is supposed to answer
authoritatively. Clearing all `GIT_*` would additionally drop:

- `GIT_CONFIG_GLOBAL` / `GIT_CONFIG_SYSTEM` / `GIT_CONFIG_NOSYSTEM`, which a harness may set
  precisely to *increase* isolation;
- `GIT_TRACE*`, for debuggability;
- `GIT_AUTHOR_*` / `GIT_COMMITTER_*`, for commit determinism.

That is strictly more collateral for no gain against the failure mode above, so those are left
untouched. `sanitize` removes the set rather than overwriting it: there is no correct value to
assign, and an inherited-but-empty var is not the same as an absent one to git (git 2.43
hard-fails an empty `GIT_DIR` with `fatal: not a git repository: ''`).

## Why the deletion guard sits beside the definition

`repo_redirect_vars_covers_the_removal_floor`, in reify-git-env's own tests, names each entry
of `REPO_REDIRECT_VARS` independently as a containment FLOOR. The list may still GROW without a
lockstep test edit, but an entry cannot be silently DELETED from it.

Every other test of the set, in the crate and in its consumers, iterates the set itself to
assert the code removes what it lists, so all of them stay green through a deletion. The floor
test is the only one that is not self-referential. It lives in the crate that DEFINES the
constant so an editor working only in that crate gets the signal locally rather than from a
reverse dependency.
