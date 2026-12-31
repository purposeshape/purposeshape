# sccache: what the cache key depends on, and what does not hit across worktrees

Established 2026-11-18 for sccache 0.14.0 (then the installed version) by reading the `v0.14.0` source and
by experiments against a private server. Re-checked 2026-12-18 against the `v0.21.0` source, the version
`scripts/setup-dev.sh` pins; the pin's one home is `scripts/lib_pinned_build_tools.sh` (task 12401). A host
keys compiles with it only once setup-dev.sh has run there since the pin landed. The re-check read source
only. What sccache hashes and what it refuses, below, was read in the 0.21.0 source.
Every count, hit rate and timing is a 0.14.0 measurement that has not been repeated on 0.21.0.

This note is the one home for the question "does sccache share compiles across worktrees?". The short
answer: only partly, and much less than older documents assume.

The full study (method, per-seat evidence, an independent critique, raw data) is in dark-factory at
`plans/sccache-path-key-study-2026-11-18/REPORT.md`. The laptop experiment that prompted it is at
`plans/warm-lane-hosts-study-2026-11-17/STAGE1-RESULTS.md`.

## What goes into a Rust key

`RustHasher::generate_hash_key` in `src/compiler/rust.rs` hashes, at 0.21.0, among other things:

- the working directory of the compile;
- every `CARGO_*` environment variable except `CARGO_MAKEFLAGS`, `CARGO_REGISTRIES_*`, `CARGO_TARGET_DIR`,
  `CARGO_BUILD_*` and `CARGO_ENCODED_RUSTFLAGS` (0.14.0 excluded only `CARGO_MAKEFLAGS`,
  `CARGO_REGISTRIES_*` and `CARGO_BUILD_JOBS`). The canonical-build-path guard, below, removes
  `CARGO_INCREMENTAL`, `CARGO_TERM_*` and `CARGO_LOG` before sccache sees them;
- the value of every environment variable rustc lists in its dep-info output, that is, everything the
  crate reads with `env!` or `option_env!`. An unset `option_env!` variable keys differently from an empty
  one;
- the whole contents of every `--extern` rlib or rmeta. A dylib extern, which is how a proc-macro arrives,
  is hashed by its `.rustc` metadata section alone (0.14.0 hashed the whole file);
- for each bundled static library named by `-l static=`, its archive member names and their contents. A
  `-l static:-bundle=` library is not hashed, since it is not copied into the rlib;
- the argument string, minus `--out-dir`, `-L`, `--extern`, `--check-cfg` and `--diagnostic-width`.

With `SCCACHE_BASEDIRS` set, a basedir is stripped from the working directory, from the argument string
and from `CARGO_*` and env-dep values wherever a path starts in them. A stripped value is marked so it never
keys like an unstripped one. For env-dep values the compile's cargo build root (the nearest ancestor of
`--out-dir` holding `.rustc_info.json` or `CACHEDIR.TAG`) counts as one more basedir, so a build script's
`OUT_DIR` is stripped too. `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS` names env-deps to hash unstripped. With
`SCCACHE_BASEDIRS` unset, nothing is stripped and the list above applies as written.

An incremental compile (`-C incremental=`) is not cached unless the compile's environment sets
`SCCACHE_ALLOW_INCREMENTAL=cache`; 0.14.0 never cached one. When it is cached, the incremental directory is
left out of the key.

Source files are hashed by content only. Cargo's `-C metadata` hash is the same in every worktree.

## What that means for reify

Reify runs with `SCCACHE_BASEDIRS` unset: `scripts/canon_cache.py`, which starts the only sccache servers
reify's Rust builds use (`docs/notes/host-sccache-retirement.md`), does not set it, so the bullets below hold
at 0.21.0. Their counts and savings were measured on 0.14.0.

- **Every workspace library misses at a path it has not been built at.** Cargo runs rustc for a workspace
  member with the worktree root as the working directory and sets `CARGO_MANIFEST_DIR` and
  `CARGO_MANIFEST_PATH` under it. Each of the three is enough on its own.
- **About a third of registry libraries miss too.** A registry crate that reads `env!("OUT_DIR")`
  (`serde_core`, `serde`, `thiserror` and others) gets `<worktree>/target/...` in its key. Its rlib then
  embeds that path, so every crate depending on it misses as well. In a task verify's scope, 680 of 995
  registry library units are free of this and hit at any path.
- **The same path with an empty `target/` hits everything cacheable.**
- **Test binaries, bins, build scripts and proc-macros are never cached**, at any path (sccache reports
  them as `crate-type`; both `crate-type` refusals are still in 0.21.0's `parse_arguments`).
- **Under `cargo clippy`, no workspace unit is cached.** Cargo passes rustc's absolute path as the first
  argument to `clippy-driver`; sccache treats that as a second input file and refuses the compile
  (`multiple input files`). With `RUSTC=rustc` in the environment cargo passes the literal `rustc`, which
  sccache recognises, and workspace libraries become cacheable under clippy. The refusal and the
  literal-`rustc` exception are both unchanged at 0.21.0. In a toy workspace the lint
  output was replayed on a hit, clippy and `cargo check` entries stayed separate, and adding
  `-- -D warnings` produced a different key. Measured on reify it saves about 1.2 CPU-minutes per
  cold-target verify (37 library units), so it is not adopted in `verify.sh`.
- C and C++ objects built by `cc` with `-g` carry the working directory in their preprocessed output, so
  a workspace build script's objects miss at a new path.

## What does not help

Measured on 0.14.0:

| Measure | Result |
|---|---|
| `RUSTFLAGS=--remap-path-prefix=<root>=...` | Worse. The flag text is hashed, so registry crates miss too. |
| cargo `trim-paths` | Not stable on the pinned toolchain; it also injects per-path remap flags. |
| A symlink at a fixed path | No effect. Cargo and rustc use the physical directory. |
| `SCCACHE_BASEDIRS` | On 0.14.0, C and C++ only: releases 0.14.0 to 0.19.0 never apply it to Rust. From 0.20.0 it applies to Rust keys too; see below. |

Rust keys honour basedirs from 0.20.0: `src/compiler/rust.rs` has no basedir handling in the 0.19.0 source
and strips basedirs in the 0.20.0 and 0.21.0 sources. In 0.20.0 the basedirs come only from the server's
configuration, so every worktree root had to be listed when the server started. In 0.21.0 a compile's own
environment can set `SCCACHE_BASEDIRS` for that compile (`compile_basedirs` in `src/config.rs`), falling
back to the server's, so that constraint no longer holds as written. For reify a basedirs-only scheme would
still miss on `tree-sitter-reify`, `reify-kernel-occt` and `reify-kernel-openvdb`: their static archives
are built by `cc` from sources under `OUT_DIR`, `cc` names each object by a hash of the source directory,
and 0.21.0 still hashes each member's name with its contents and strips no basedir from either
(`hash_regular_archive` in `src/util.rs`, unchanged since 0.14.0). Most of the workspace depends on one of
those three. This records what 0.21.0 does; reify's mechanism stays the canonical build path below.

## What does help

- **Build at a path that was built before.** A stable worktree path per verify slot gives full hits with a
  cold `target/`; keeping the `target/` as well is better still, because cargo then skips the compile
  without asking sccache.
- **One canonical path for every worktree**, by binding the worktree at a fixed path in a mount namespace.
  Measured on reify on 2026-11-18: a task verify's four build steps from a never-built real path, bound at
  the canonical path with an empty `target/`, gave 1,150 hits and 0 misses, the same as a same-path build,
  and the tests of three packages that read files through baked paths passed inside the namespace (a test
  binary built there fails with a missing-file error when run outside it). The sccache server reads sources
  and writes outputs itself, so it has to run inside the same namespace; servers in different namespaces
  cannot share a local disk cache live, because each only knows the entries present when it started plus
  its own. From the host, a namespaced process's working directory reads as the canonical path, so
  anything that identifies a lane's processes by path has to change first.

  The repository now does this. The contract is dark-factory
  `plans/canonical-build-path-shared-cache-prd.md`; in brief:
  - `scripts/canon_run.py` and `scripts/canon_cache.py` run a build at the canonical path under the host
    policy (`shared`, `mixed` or `incremental`). Under `shared` and `mixed` each outermost invocation
    that runs at the canonical path starts a private sccache server on the unix socket
    `<CANON>/target/.reify-sccache.<pid>.sock`, whatever `CARGO_TARGET_DIR` or `--target-dir` names,
    reaching the WebDAV store through a loopback relay, or a local fallback cache when the store is
    unreachable. `scripts/canon_store.py` is the store link: the probe that decides whether the store
    is reachable, that loopback relay, and the watchdog that cuts it when the store goes away.
  - The guard `scripts/canon-bin/guard/sccache` sends `-march`/`-mtune`/`-mcpu=native` and
    `target-cpu=native` compiles around the cache. It also hides `CARGO_INCREMENTAL`, `CARGO_TERM_*` and
    `CARGO_LOG` from sccache's key, so registry crates key the same under `shared` and `mixed`. cargo
    gets the incremental setting from the environment because a `cargo --config` is not forwarded to
    external subcommands such as nextest.
  - `CARGO_HOME` is pinned to `/tmp/reify-agent-cargo-home` in every policy.
  - Only a supervised invocation writes a `build_cache` record, to `REIFY_VERIFY_EVENT_LOG` when set and
    to `<build dir>/.reify-canon-journal.jsonl`: one at the canonical path, or one at its real path on an
    enabled host with reason `legacy_build_dir` or `canon_unavailable`. A disabled host, a build directory
    outside the tree, a pass-through command and a nested invocation write nothing.
  - The journal and the session files are per-tree state. `scripts/drop-canon-invocation-files.py`
    removes them from every warm-lane copy (base refresh and lane seed), and `canon_cache.open_session`
    removes session files whose supervisor is dead.

## Soundness

Serving a library built at another path is sound for reify today: the path appears in such an artefact
only in debuginfo and in the rmeta source map, and no non-test library source bakes a path it reads at run
time. Every functional use of `env!("CARGO_MANIFEST_DIR")`, `CARGO_BIN_EXE_*` and the like is in a test
binary, bin or build script, which sccache does not cache. That would change if a library started reading
`CARGO_MANIFEST_DIR` through a proc-macro at expansion time, which leaves no dep-info record.

The conclusion stands at 0.21.0 for reify's configuration. With `SCCACHE_BASEDIRS` unset, env-dep values are
hashed unstripped, as on 0.14.0, so a library that bakes `env!("CARGO_MANIFEST_DIR")` still keys on its
path. Setting basedirs would strip those values. Upstream's own comment in `generate_hash_key` says a crate
that bakes such an env-dep must not hit across checkouts; `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS` is the
opt-out for it.
