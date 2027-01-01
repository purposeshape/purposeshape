# The host-wide sccache server and its store are retired

## What changed

`scripts/setup-dev.sh` no longer installs `sccache.service`, the host-wide sccache server on
127.0.0.1:4226 with its store in `~/.cache/sccache` (#13263; ruled by Leo on 2026-12-30, dark_factory
esc-14977-1). On a host that still has the unit, setup-dev.sh says so and leaves it alone. Removing it is the
one-time step below.

## What builds use now

- **CANON builds** are unaffected. `scripts/canon_cache.py` gives each one its compiler cache from the host
  policy: none under `incremental`, a private server under `shared` and `mixed`.
- **Real-path verifies** (the offline deep-test lane, the main checkout's own gates) run uncached. Verify
  removes `RUSTC_WRAPPER` and `CARGO_BUILD_RUSTC_WRAPPER`, whatever the caller exported.

Two things can still start sccache's own on-demand server on 127.0.0.1:4226: `scripts/build-manifold-deps.sh`,
which uses sccache as its cmake launcher, and a caller who exports `RUSTC_WRAPPER=sccache` for a real-path
cargo. That server has a 10 GiB cap by default, keeps its store in `~/.cache/sccache` (under `$XDG_CACHE_HOME`
when that is set), and exits when idle.

## Why verify does not fall back to that server

An sccache server runs the compiler and writes its outputs itself, under the sandbox of whoever started it.
Measured 2026-12-30 with sccache 0.21.0 on a private port: with a server started by a landlocked client, an
unsandboxed compile of another tree failed (exit 254, "Failed to write dep-info ... Permission denied"). After
`sccache --stop-server` the same compile passed. `sccache.service` prevented this by always holding the port.
Without it, one sandboxed agent could fail the offline lane or a main-checkout gate.

If you meet that failure in a build of your own, run `sccache --stop-server`, or unset `RUSTC_WRAPPER`.

## One-time host step (operator)

Run this once on each host where `systemctl --user cat sccache.service` finds the unit, after #13263 has
landed. Run the commands in this order, without a pause between them:

```bash
systemctl --user disable --now sccache.service
rm -f ~/.config/systemd/user/sccache.service
rm -rf ~/.config/systemd/user/sccache.service.d
systemctl --user daemon-reload
mv ~/.cache/sccache ~/.cache/sccache.retired
sccache --stop-server     # "couldn't connect to server" is fine
rm -rf ~/.cache/sccache.retired
```

**The delete is IRREVERSIBLE. There is no backup of the store, which held 501 GB on the workstation on
2026-12-29.** Treat the first command as the point of no return: the next on-demand server evicts the old
store down to its own cap at its first compile (measured 2026-12-30, 0.21.0).

The `mv` comes before the slow delete so that no server works on a store that is being deleted. A server that
is still running when its store vanishes keeps passing builds but caches nothing until it exits (measured
2026-12-30, 0.21.0), hence the `--stop-server` after it.

**Do not touch** `~/.cache/build-cache-store`, the canonical shared store that `build-cache-store.service`
serves, or `~/.cache/reify-canon`, the CANON builds' local fallback cache.

The merge queue need not be idle. A compile whose server stops under it prints "The server looks like it shut
down unexpectedly, compiling locally instead" and passes (measured 2026-12-30, 0.21.0).

Check afterwards that `systemctl --user cat sccache.service` finds no files, and that `~/.cache/sccache` is
absent or small.

## Undo

Revert #13263 and re-run `scripts/setup-dev.sh`. The unit comes back with an empty store.
