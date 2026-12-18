# The hold on the old evaluation core

**Task #10510 | 2026-11-25**

Reify's evaluation engine is being replaced. A new core is built beside the
old orchestration, the new engine is brought to full coverage, and then every
surface (CLI, language server, GUI) switches in one release that also deletes
the old orchestration. Until that release, work on the old orchestration is
held: an agent spent on it is working on code that is due for deletion.

This note, with the list beside it, is the one place that says what "the old
orchestration" is and how a task is held or released. Task #10510 is the
holder and points here.

## The files

The held files and the holder's id are data in
[`old-evaluation-core-hold.toml`](old-evaluation-core-hold.toml) beside this
note, their one home: one repo-relative path per entry, a trailing slash
naming a directory. They are matched one by one, never by a prefix of the
crate's name: the new core lives in a crate of its own, and a prefix match on
`crates/reify-eval` would sweep its tasks into the hold. `registration_only`
marks `lib.rs`.

Everything else is kept code and is not held: the expression evaluator, the
compiler, the geometry kernels, the solvers, FEA and the other analyses,
tolerance mathematics, selectors, the stdlib, the CLI and GUI shells, the
language server. `lib.rs` is on the list because the old engine's public
surface lives there; a task that touches it only to register a module is not
old-orchestration work.

## The rule

A task is old-orchestration work if doing it means refactoring, patching,
extending or documenting the held files. Judge by what the task changes, not
by its file list alone: a task can list `engine_eval.rs` and be a solver
change with one call site, or list only kept files and be a patch to an old
mechanism.

- **Do not plan or land a change to these files** unless the task has been
  released from the hold by name (below).
- **A new task that is old-orchestration work is filed held.** This covers
  follow-ups and reviewer suggestions as well as planned work.
- A defect in the old engine that a user can see is still worth a task: its
  record is what the new engine's tests are written from. File it held.

## When a held task is released

The hold exists to avoid spending tokens and verify throughput on work that
is thrown away at the switch. The aim is to bring the new core to maturity
and switch as soon as possible, so an old-core edit is released whenever
doing it serves that aim better than holding it would (project owner,
2026-12-17). Weigh how much of the task's work the switch throws away, not
only which files it lists.

The new core comes first. Beside it, work of lasting value goes ahead where
that is cheap, and a small edit to the held files is tolerated where such
work entails it (project owner, 2026-12-06). Apply this in order:

1. A task of the new core, or one that a new-core task needs, is never held.
2. The task's substance must survive the switch: its value is in kept code,
   and the new core's design has neither replaced the thing nor ruled it out.
   A small diff in the held files does not make a task kept-code work. If the
   substance does not survive, the task is not released: it stays held until
   it is settled (next section).
3. Its edit to the held files must be entailed and small. Entailed: the
   kept change does not compile, or has no effect anyone can observe, without
   it. Small: it follows a type, adapts a call site or adds a registration
   arm, and adds no state, pass, change of evaluation order or new function
   carrying logic. About 25 code lines is the guide, not a gate. Then the
   whole task is released.
4. Where the held part is larger, the task is split only when the kept part
   is worth a merge of its own: about 500 lines or more of new work, coherent
   and testable in isolation, and still relevant on the new core. Merges are
   limited by verify throughput, at about the same cost for every task, so a
   small kept part is poor value. If any of the three is in doubt, the whole
   task stays held.
5. A branch far behind main counts as cost, not as progress. A released task
   runs at low priority and never ahead of a new-core task.

A hold question is put to the project owner with a recommendation under this
test. The release itself stays the owner's, by name (below).

## Settling held work as the new core grows

A hold parks a task until its fate is known. It is not where the task
stays. The project owner's principle (2026-12-17):

1. Make sure that no useful work requirement is lost.
2. Avoid doing work that is going to be wasted, such as substantial work on
   files that are then deleted.
3. Settle the fate of each held task at the right time, as the new core
   takes shape.

The right time is when a new-core plan that covers the task's area has been
decomposed. Every held task in that area is then read against the plan and
gets one of three outcomes:

- **The new core needs the work.** Re-specify or amend the task so that it
  applies to the new core, and release it (below).
- **The work only addresses defects or shortcomings of the old core.**
  Cancel it; no ruling on the individual task is needed. First move any
  requirement that is still useful on the new core onto a live task: a plan
  leaf, a decision gate, or the task for the switch release (#10551). Then
  settle the task's dependents (see "Cancelling a held task").
- **Its fate is not yet known.** It stays held, and its text names what
  will settle it.

## Holding and releasing one task

A task is held by an ordinary dependency edge on #10510, which never
dispatches.

- **To hold:** `add_dependency(task, 10510)`.
- **To release:** `remove_dependency(task, 10510)`, and record on the task why
  it is wanted before the switch, in `metadata.old_core_release`
  (`reason`, `approved_by`, `approved_at`). A release is the project owner's
  decision. If only part of a task is kept-code work, narrow its text to that
  part when it is released, or split it.
- **Never mark #10510 `done` or `cancelled`.** Either releases every held
  task at once. It is released, or its remaining tasks cancelled, in the
  release that deletes the old orchestration.
- **Never replace a held task's dependency list** in a way that drops #10510.
  Add and remove single edges.

## Cancelling a held task

A cancelled dependency counts as satisfied, so cancelling a held task
releases whatever depends on it. The exception is a cancelled task that
declares `metadata.delivered_checks`: its dependents then wait for a check
that can no longer pass. Settle a task's dependents before cancelling it.

## Detection

`reify-audit --pattern POLDCORE` (the `/audit` skill) reports each open task
that meets the mechanical rule (half or more of its `metadata.files`, tests
excluded, are held) yet has no edge on the holder and no
`metadata.old_core_release`; a task whose only held file is `lib.rs` is
reported at Low. It also reports the holder's own state: closed, absent, or
no longer kept from dispatching.

It cannot see a task that lost its edge unless the task meets the rule: the
store records a hold only as the edge itself, so such a task looks like one
never held. No list of held tasks is kept in the repo.
