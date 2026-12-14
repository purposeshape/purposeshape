# What an instance costs, measured on the core's counters

A dated snapshot: measured on 2026-12-08, on main 61a1b4ce4e with the
measurement of task 10664 (instances-on-the-core leaf υ) on top. It is not
maintained afterwards. Rows that a later task makes stale stay as they were
measured; a newer measurement is a new note.

Its readers:

- task 10610, the solve kinds;
- task 10611, the geometry and compute kinds;
- task 10551, the session layer;
- `docs/instance-kinds-design.md` section 15.2, "Cost per instance in the
  index".

## How to produce it again

```text
REIFY_INSTANCES_COST_SIZES=100,1000,10000 cargo test --release -p reify-eval-instances --test instance_cost -- --nocapture --test-threads=1
```

The rows are printed by the two tests in
`crates/reify-eval-instances/tests/instance_cost/sharing.rs`. With the
variable unset, the same tests run in the merge gate at N = 100 against
N = 1, and assert what the first finding below says they assert. The
tables below are the printed rows reformatted: a table per model in place
of the model column, and thousands separators in the count columns. The
per-added-instance tables are derived from them by hand. Run it in
release and on one thread: `--test-threads=1` keeps each test's rows
together. The run these rows come from took 19 min 57 s of wall clock,
with a largest resident set of 697 MB, on a host whose load average was
about 120. That is guidance for running it again, not a measurement:
time and memory are outside this report.

Each measurement loads its model on a host of its own, through the public
`Host` of `reify-eval-instances`, so every count starts at zero.

## The models

Every model has this definition:

```reify
structure def Part { param t : Length = 3mm  pub let area = t * t  constraint t > 1mm }
```

and a root `Asm` holding N of it. Written out at N = 3:

**Identical subs.**

```reify
structure def Asm {
  sub p0 : Part
  sub p1 : Part
  sub p2 : Part
}
```

**Collection.**

```reify
structure def Asm { sub xs : List<Part>  constraint xs.count == 3 }
```

**Made values.** `area` is `pub`, or reading it from `Asm` is refused.

```reify
structure def Asm {
  let v0 = Part(t: 3mm)
  let a0 = v0.area
  let v1 = Part(t: 3mm)
  let a1 = v1.area
  let v2 = Part(t: 3mm)
  let a2 = v2.area
}
```

## The two demand shapes

- **Together.** Only `Asm/summary`, in one request: what `check` asks.
- **One after another.** Each of these paths in a request of its own, in
  this order, then `Asm/summary`:
  - identical subs: `Asm.p0/summary`, `Asm.p1/summary`, …;
  - collection: `Asm.xs[0]/summary`, `Asm.xs[1]/summary`, …;
  - made values: `Asm.a0`, `Asm.v0/made[0]/summary`, `Asm.a1`,
    `Asm.v1/made[0]/summary`, ….

In both shapes the root's summary is the same answer at every N; the tests
assert it.

## The counts

Every counter `reify_eval_core::Counters` has is reported, read after the
root's summary answered. Kinds are named without the `instances.` every
kind of this crate shares, and only where non-zero. "Stored results" is
how many results the core's store holds at that moment, by kind.

### Identical subs

| N | asking | body runs by kind | body runs | store lookups | paths resolved | index entries touched | sections | answers re-derived | stored results | stored results by kind |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | one after another | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 | 10 | 18 | 14 | 14 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 1 | together | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 | 10 | 17 | 14 | 14 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 100 | one after another | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 | 10 | 2,988 | 905 | 905 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 100 | together | arguments-verdict=1, cell=200, constraint=100, definition-table=1, instance=101, member-table=1, summary=101 | 505 | 1,205 | 905 | 905 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 1,000 | one after another | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 | 10 | 29,988 | 9,005 | 9,005 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 1,000 | together | arguments-verdict=1, cell=2000, constraint=1000, definition-table=1, instance=1001, member-table=1, summary=1001 | 5,005 | 12,005 | 9,005 | 9,005 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 10,000 | one after another | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 | 10 | 299,988 | 90,005 | 90,005 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |
| 10,000 | together | arguments-verdict=1, cell=20000, constraint=10000, definition-table=1, instance=10001, member-table=1, summary=10001 | 50,005 | 120,005 | 90,005 | 90,005 | 0 | 0 | 10 | arguments-verdict=1, cell=2, constraint=1, definition-table=1, instance=2, member-table=1, summary=2 |

Per added instance, (X(N) − X(1)) / (N − 1):

| N | asking | index entries touched | paths resolved | store lookups | stored results | body runs |
|---:|---|---:|---:|---:|---:|---:|
| 100 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 100 | together | 9.00 | 9.00 | 12.00 | 0.00 | 5.00 |
| 1,000 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 1,000 | together | 9.00 | 9.00 | 12.00 | 0.00 | 5.00 |
| 10,000 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 10,000 | together | 9.00 | 9.00 | 12.00 | 0.00 | 5.00 |

### Collection

| N | asking | body runs by kind | body runs | store lookups | paths resolved | index entries touched | sections | answers re-derived | stored results | stored results by kind |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | one after another | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 | 13 | 24 | 19 | 19 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 1 | together | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 | 13 | 22 | 19 | 19 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 100 | one after another | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 | 13 | 2,994 | 910 | 910 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 100 | together | arguments-verdict=1, cell=201, collection=1, constraint=100, definition-table=1, instance=101, member-table=1, summary=102 | 508 | 1,408 | 910 | 910 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 1,000 | one after another | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 | 13 | 29,994 | 9,010 | 9,010 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 1,000 | together | arguments-verdict=1, cell=2001, collection=1, constraint=1000, definition-table=1, instance=1001, member-table=1, summary=1002 | 5,008 | 14,008 | 9,010 | 9,010 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 10,000 | one after another | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 | 13 | 299,994 | 90,010 | 90,010 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |
| 10,000 | together | arguments-verdict=1, cell=20001, collection=1, constraint=10000, definition-table=1, instance=10001, member-table=1, summary=10002 | 50,008 | 140,008 | 90,010 | 90,010 | 0 | 0 | 13 | arguments-verdict=1, cell=3, collection=1, constraint=1, definition-table=1, instance=2, member-table=1, summary=3 |

Per added instance, (X(N) − X(1)) / (N − 1):

| N | asking | index entries touched | paths resolved | store lookups | stored results | body runs |
|---:|---|---:|---:|---:|---:|---:|
| 100 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 100 | together | 9.00 | 9.00 | 14.00 | 0.00 | 5.00 |
| 1,000 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 1,000 | together | 9.00 | 9.00 | 14.00 | 0.00 | 5.00 |
| 10,000 | one after another | 9.00 | 9.00 | 30.00 | 0.00 | 0.00 |
| 10,000 | together | 9.00 | 9.00 | 14.00 | 0.00 | 5.00 |

### Made values

| N | asking | body runs by kind | body runs | store lookups | paths resolved | index entries touched | sections | answers re-derived | stored results | stored results by kind |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | one after another | arguments-verdict=2, as-value=1, cell=4, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 | 15 | 38 | 22 | 22 | 0 | 0 | 15 | arguments-verdict=2, as-value=1, cell=4, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 1 | together | arguments-verdict=2, as-value=1, cell=4, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 | 15 | 37 | 22 | 22 | 0 | 0 | 15 | arguments-verdict=2, as-value=1, cell=4, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 100 | one after another | arguments-verdict=2, as-value=1, cell=103, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 | 114 | 6,176 | 1,705 | 1,705 | 0 | 0 | 114 | arguments-verdict=2, as-value=1, cell=103, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 100 | together | arguments-verdict=101, as-value=100, cell=400, constraint=100, definition-table=1, instance=101, made-list=100, member-table=1, summary=101 | 1,005 | 3,205 | 1,705 | 1,705 | 0 | 0 | 114 | arguments-verdict=2, as-value=1, cell=103, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 1,000 | one after another | arguments-verdict=2, as-value=1, cell=1003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 | 1,014 | 61,976 | 17,005 | 17,005 | 0 | 0 | 1,014 | arguments-verdict=2, as-value=1, cell=1003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 1,000 | together | arguments-verdict=1001, as-value=1000, cell=4000, constraint=1000, definition-table=1, instance=1001, made-list=1000, member-table=1, summary=1001 | 10,005 | 32,005 | 17,005 | 17,005 | 0 | 0 | 1,014 | arguments-verdict=2, as-value=1, cell=1003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 10,000 | one after another | arguments-verdict=2, as-value=1, cell=10003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 | 10,014 | 619,976 | 170,005 | 170,005 | 0 | 0 | 10,014 | arguments-verdict=2, as-value=1, cell=10003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |
| 10,000 | together | arguments-verdict=10001, as-value=10000, cell=40000, constraint=10000, definition-table=1, instance=10001, made-list=10000, member-table=1, summary=10001 | 100,005 | 320,005 | 170,005 | 170,005 | 0 | 0 | 10,014 | arguments-verdict=2, as-value=1, cell=10003, constraint=1, definition-table=1, instance=2, made-list=1, member-table=1, summary=2 |

Per added instance, (X(N) − X(1)) / (N − 1):

| N | asking | index entries touched | paths resolved | store lookups | stored results | body runs |
|---:|---|---:|---:|---:|---:|---:|
| 100 | one after another | 17.00 | 17.00 | 62.00 | 1.00 | 1.00 |
| 100 | together | 17.00 | 17.00 | 32.00 | 1.00 | 10.00 |
| 1,000 | one after another | 17.00 | 17.00 | 62.00 | 1.00 | 1.00 |
| 1,000 | together | 17.00 | 17.00 | 32.00 | 1.00 | 10.00 |
| 10,000 | one after another | 17.00 | 17.00 | 62.00 | 1.00 | 1.00 |
| 10,000 | together | 17.00 | 17.00 | 32.00 | 1.00 | 10.00 |

## Findings

- **G2, one after another: N identical instances cost the body runs of
  one.** For identical subs and for a collection's elements, every kind's
  body runs at N = 100, 1,000 and 10,000 equal those at N = 1, and so do
  the stored results. For made values, the instance, as-value, made-list,
  summary, constraint and arguments-verdict kinds stay at their N = 1
  runs. Cells grow by exactly one per added value: each reader `a{i}`
  reads a different member, so each is a computation of its own. The
  gate asserts part of this, one after another at N = 100 against N = 1:
  for identical subs and for a collection, every kind's body runs
  (`n_identical_instances_asked_one_after_another_cost_the_body_runs_of_one`);
  for made values, the body runs and the stored results of the instance,
  as-value and made-list kinds
  (`equal_values_made_at_n_sites_are_one_stored_result`). It also asserts
  that each path asked before the root's answers a summary or a value.
  The rest of this finding is read off the rows, not asserted.
- **Together, body runs grow linearly with N.** Per added instance: 5 for
  identical subs and for a collection (an instance, its summary, its
  constraint and two cells), and 10 for made values. The stored results
  do not grow beyond the one-after-another census: at every N they equal
  it, so the repeated runs add no stored result. For made values that
  census itself grows, by one cell per reader. The summary reads its N
  children in one batch, and the core does not yet join a run in
  flight: contract section 10's "the same computation is not run twice
  at once", owned by core ζ (#10570) and escalated as esc-10664-1. These
  rows go stale when #10570 lands. The gate asserts only that the root's
  summary is the same answer in both shapes.
- **Per-path bookkeeping grows by a constant per instance, at every N.**
  Paths resolved and index entries touched grow by exactly 9 per sub or
  element and by 17 per made value with its reader, in both shapes; the
  two counters are equal in every row. Store lookups grow by 30 per sub
  or element asked one after another, and by 12 (subs) or 14 (elements)
  together; by 62 and 32 per made value. No figure has a term above
  linear. This is the bookkeeping per path that contract G2 says
  remains, and Part D's "sharing index entries between identical
  instances", which is to be taken up only when a measurement shows
  per-path bookkeeping dominating. This is that measurement in counts:
  in the one-after-another shape it is the only cost an identical
  instance adds, at no body run and no stored result. Whether it
  dominates in time is not something these counters show.
- **Values.** N equal values `Part(t: 3mm)` made at N sites are one stored
  instance result. The instance kind stores 2 results at every N and in
  both shapes, `Asm`'s and one `Part`'s, and as-value and made-list store
  1 each. That one `Part` result serves the N made instances
  `Asm.v{i}/made[0]`, each asked for its summary, and the N values opened
  at their holding cells, which each `a{i}` reads through (`v{i}.area` is
  the ref `v{i} / open / area`, design section 7.2). So the opened value
  at each holding cell shares the made instance's result. The readers are
  N cells, one per `a{i}`. Design 15.2's "an opened value per holding
  cell" costs, in this model, 17 index entries touched per value and its
  reader: 170,005 at N = 10,000.

## The counters

- Every counter of `Counters` is reported: body runs by kind, sections,
  paths resolved, store lookups, index entries touched and answers
  re-derived.
- Index entries touched is the core's count of touches of an index
  entry, not a count of entries. These models are evaluated in one
  snapshot with no edit, so nothing is inherited: no entry is confirmed,
  or removed before it is confirmed. In every row it equals paths
  resolved, so each touch here is one answer filed in an index, one per
  path. That is the count of index entries design 15.2 asks for.
- Stored results are not a counter. They are counted by walking the store
  with `Core::selected_store`, keeping none, through the host's
  `Host::stored_results`. They are a census of the store when read, not a
  count since the core was built: a trim could lower them.
- `sections` and `answers re-derived` are 0 in every row. No instance kind
  uses a resource, so no section runs, and the host runs without the
  core's debug mode, which is the only thing that re-derives an answer.
- No counter the PRD names is missing.
