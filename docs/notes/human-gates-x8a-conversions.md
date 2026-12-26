# Human gates: X8a conversions for reify (task 9751)

The single home of what task 9751 changed about reify's human gates: the ruling,
each gate's disposition, the 5254 predicate's thresholds and their basis, the
standing rules the escalation watcher routes three gates to, the gates left as
filed, and the task-record writes that apply all of it.

## Ruling (Leo, 2026-11-03)

Leo, ruling on seat X8a of the 2026-11-01 portfolio review, verbatim:

> the pain is remembering (or re-deciding) effort, so only fold/remove truly redundant calls for my attention.

- Source: dark-factory `plans/portfolio-review-2026-11-01/seats/X8a-gates-df-reify.md`, §2 "Per-gate
  table", the reify rows. X8a judged four reify gates AUTOMATE (5254, 7029, 8411, 8857) and five
  DELEGATE (7087, 7700, 8500, 8519, 9617).
- Task 9751 carries the scope, and was filed under this ruling: act only on the AUTOMATE and DELEGATE
  verdicts. Out of scope: the cluster folds (dogfood, FEA, M-WASTE, review-all), the FOLD verdicts 5286
  and 8456, and every KEEP and RETIME verdict. 6866 (RETIRE) was already cancelled by the filing
  session.
- Two mechanisms are used:
  - one `before_done` predicate (5254), which pages Leo only when the check says a human is needed;
  - `metadata.x_preauthorised_spawn` on three DELEGATE gates (7087, 8500, 8519). Each stays a
    deterministic pure gate with its dependencies unchanged, so it fires exactly when it would have.
    The watcher then spawns a session that runs the gate's standing rule below, and only the rule's
    escape rows page Leo (dark-factory `skills/escalation-watcher/SKILL.md` §"Pre-authorised gate
    spawn").
- Both fail safe. A predicate that exits non-zero pages exactly as the gate does today. If the
  watcher's check finds a section below insufficient to pre-authorise the spawn, the gate is asked
  exactly as it is today.

## Gate dispositions

| id | X8a verdict | status at 2026-12-09 | action | what still pages Leo |
|---|---|---|---|---|
| 5254 | AUTOMATE | pending; waits on FOLD gate 5286 (pending, left as filed) | `before_done` predicate, §"#5254: predicate" | a non-zero predicate exit, or a runner timeout |
| 7029 | AUTOMATE | cancelled 2026-11-19, with its FOLD twin 8456 | none | nothing |
| 8411 | AUTOMATE | pending; held by Leo's 2026-12-02 ruling "Hold all of it" | not converted, §"Not converted" | the gate as filed |
| 8857 | AUTOMATE | cancelled 2026-11-26 | none | nothing |
| 7087 | DELEGATE | pending; waits on 7079 | `x_preauthorised_spawn`, §"#7087: standing rule" | that section's escape rows |
| 7700 | DELEGATE | blocked; esc-7700-1 pending at L2 since 2026-12-09T12:06Z | not converted, §"Not converted" | esc-7700-1 as filed |
| 8500 | DELEGATE | pending; waits on 8495 | `x_preauthorised_spawn`, §"#8500: standing rule" | that section's escape rows |
| 8519 | DELEGATE | pending; waits on 5197 | `x_preauthorised_spawn`, §"#8519: standing rule" | that section's escape rows |
| 9617 | DELEGATE | pending; waits on 11508 and dark_factory 7858 | not converted, §"Not converted" | its next escalation, which Leo's 2026-12-08 ruling asks for |

Every converted gate keeps one more route to Leo: a direct ruling Leo makes on the gate after
2026-11-03 governs over its standing rule here.

## #5254: predicate

`scripts/check-merge-verify-cpu-program.py` is read-only. It reads the project's
`data/orchestrator/runs.db` (opened `mode=ro`) and the offline-lane pass records under
`data/orchestrator/offline-lane/`. Exit codes: `0` every check holds; `1` a savings or coverage check
failed, or had no sample to judge; `2` unreadable input (a missing or unreadable `runs.db`, or a
malformed `merge_verify`/`merge_finalized` event, including a `merge_verify` without a runner) or a
usage error. It never exits `75`: 5254 declares no `recheck_secs`. Detail lines go to stderr, and the
final stdout line is one compact JSON verdict of at most 400 chars (dark-factory
`docs/task-authoring.md` §6).

The record: `before_done` = `{"kind": "predicate", "script": "scripts/check-merge-verify-cpu-program.py",
"args": ["--window-days", "14", "--runner", "local", "--min-runner-sample", "10",
"--max-passing-median-min", "49", "--max-gates-per-landed", "2.26", "--max-coverage-age-days", "7"],
"timeout_secs": 300}`. The script has no defaults for these: the args are their one home.

Basis for each threshold:
- `--window-days 14`, `--max-passing-median-min 49` and `--max-gates-per-landed 2.26` are the
  2026-07-19 baseline window and figures, from `docs/notes/merge-verify-cpu-survey-2026-07.md`
  §"Cost baseline" ("median ~44–49 min wall", "2.26 gates per landed merge (14d)"). 49 is the upper
  end of the median range.
- `--runner local`: the 2026-07-19 baseline describes the `local` runner only. Measured read-only on
  reify's `runs.db` over the 14 days 2026-07-05T00:00Z to 2026-07-19T00:00Z:
  - `local` had 177 passing gates, median 39.0 min. Its 137 passing gates of at least 5 min have a
    median of 46.3, inside the survey's "~44–49".
  - `laptop`'s 59 passing gates have a median of 0.2 min. That runner then ran the narrower
    `--scope branch` verify, per the survey's CORRECTION line (DF 2822).
  - `verify-trial` did not exist; its first `merge_verify` is 2026-12-08.
  - Passing `local` gates under 5 min all but stopped after August: 0–2 a month since September. So
    the predicate counts every passing gate and needs no duration floor.
- `--min-runner-sample 10` sits well under `local`'s observed counts: 59 passing gates in the 14 days
  to 2026-12-14T14:25Z, and 177 in the baseline window. Only a runner the routing has nearly stopped
  using falls under it, and above it no one or two outliers decide the median.
- `--max-coverage-age-days 7` is the coverage age. Both offline legs complete several passes a day
  (each completed passes on 2026-12-09), so only a leg that has stopped running trips it.

Coverage: 5254 asks that three sets be "demonstrably executing somewhere on cadence". They map onto
the two offline-lane legs:
- The heavy filterset and the `#[ignore]` convergence tests both run in the `legacy_numeric` leg
  (check `heavy_and_ignored`). Since task 10837 the offline role runs the heavy filter in debug and
  release, with `--run-ignored all` on the release pass (`docs/prds/offline-deep-test-lane.md` DA3 and
  its 2026-12-08 addendum).
- Host-infra runs in the `legacy_infra` leg (check `host_infra`).
- A leg is executing when its newest completed pass (`record.json` `detect.ended_by` `exit`, timed by
  `detect.ended_at`) is no older than the max age. A red completed pass counts: the gate asks whether
  the lane runs, not whether main is green. A killed or still-running pass, or a record that does not
  parse, proves nothing and is skipped.
- The role=background main-tip sweep is not a source. It was switched off for every project on
  2026-11-29 (Leo, esc-10458-1 ruling 4) and removed by dark-factory 12492, and its log's last test
  record is 2026-12-03.

Not checked: the baseline's "57.8% of failed gates in run_all infra self-tests". That figure exists
only as failure-reason prose, which a check could reach only through an ad-hoc parser. Its effect,
re-run gates, already shows in gates per landed merge.

Runners: the runner is an explicit axis. The passing median is taken per named runner (`--runner`)
and never pooled, and the highest named-runner median is held to the limit. Unnamed runners
(`laptop`, `verify-trial`, any future host) are reported on stderr but do not decide. Otherwise a
faster host would pass the check on speed alone, and a slower one fail it on hardware alone.
Re-basing on another runner is a change to `before_done.args` together with a basis recorded here,
never a routing side-effect. Gates per landed merge stays pooled over every runner, because it counts
gates rather than timing them.

What still pages Leo:
- any non-zero exit: a savings or coverage regression, unreadable input, or an insufficient sample.
  When the named runner falls under the sample floor, that insufficient sample means routing has
  moved merges off the baseline runner, so the baseline needs a human re-basing;
- a runner timeout.

A pass sets the gate done, with the JSON verdict in `done_provenance`.

Observed, not forecast: on 2026-12-14 (`--now 2026-12-14T14:25:00Z`, the record's args, read-only
against the live stores), the predicate exited `1`:
- `local`, the judged runner: median 98.5 min over 59 passing gates;
- reported only: `laptop` 64.3 (120), `verify-trial` 20.7 (141);
- the ratio was 0.94 (411 gates for 437 landings), and both offline legs had completed a pass 1.5 h
  earlier.
The earlier pooled check, run at the same instant, gave a pooled median of 44.2 and would have
passed; the local-runner check pages. The earlier observation, over the 14 days to 2026-12-09: a
pooled median of 64.7 min (laptop 59.5, local 94.3, verify-trial 18.0) and a ratio of 0.97 (353 gates
for 363 landings).

5254 still waits on FOLD gate 5286, which pages once on its own.

## #7087: standing rule

Leo's ruling of 2026-11-03, verbatim: "the pain is remembering (or re-deciding) effort, so only
fold/remove truly redundant calls for my attention." Task 9751, filed under that ruling, routes
X8a's DELEGATE gates to the escalation watcher under a standing rule; X8a classes 7087 DELEGATE. A
session spawned for this gate is pre-authorised under that ruling to apply the rule below.

7087's own text reserves the wire-or-delete call to a human ("the wire-or-delete ruling, which stays
Leo's", its 2026-10-16 details). That text predates the ruling above. A direct ruling Leo makes on
7087 after 2026-11-03 governs over this section.

Rule (X8a): "delete unless a committed PRD names a consumer".

First spawn:
1. `git grep` the committed `docs/prds` for a production consumer of `target_fidelity`, `select_rungs`
   or the progressive-fidelity rung ladder.
2. Record WIRE (citing the PRD path and section) or DELETE in 7087's details.
3. File ONE normal implementing task for that branch's work, including 7087's existing details
   amendment: `crates/reify-eval/tests/harness_fea_solver_e2e/fdm_progressive_refinement_e2e.rs`, the
   R0 trampoline
   (`as_printed_material_r0`), the `review/briefing.yaml` known_gap, the PDROP allowlist entries citing
   7087, the R0 descriptor row that cites 7087 as owner, and the prelude typing test
   (`crates/reify-compiler/tests/harness_langcore/prelude_sub_member_typing_tests.rs`). If any file it
   needs is listed in `docs/notes/old-evaluation-core-hold.toml`, hold the filed task with
   `add_dependency(task, 10510)`; that is not a page.
4. Wire 7087 to depend on that task, then `resolve_issue(action='resume')`. This is the "hold first,
   resume second" shape of dark-factory `docs/task-authoring.md` §5, "A gate that fired prematurely":
   the runner re-files the gate when the task lands, so 7087 stays the live owner of the PDROP entries
   until the implementation is in.

Re-fire spawn (7087's details already carry the recorded WIRE or DELETE): confirm the implementing
task is done, then resume.

Escape rows that still page Leo:
- a committed PRD mentions the ladder only conditionally or speculatively, so the rule does not
  decide;
- Leo has ruled on 7087 directly since 2026-11-03.

## #8500: standing rule

Leo's ruling of 2026-11-03, verbatim: "the pain is remembering (or re-deciding) effort, so only
fold/remove truly redundant calls for my attention." Task 9751, filed under that ruling, routes
X8a's DELEGATE gates to the escalation watcher under a standing rule; X8a classes 8500 DELEGATE ("Brief
is agent-shaped"). A session spawned for this gate is pre-authorised under that ruling to apply the
rule below.

Rule (X8a):
1. Measure per-candidate in-process cost on η's two examples, and on any printer_v01-scale coupled
   model.
2. Re-read `docs/prds/v0_6/material-waste-cost-minimisation.md` §9's trigger table.
3. File one normal task per item whose trigger is met, respecting §9's "never in CI / verify paths"
   limit on parallel candidate evaluation. Otherwise record "none justified", with the measurements,
   in 8500's details.
4. `resolve_issue(action='resume')`.

Escape rows that still page Leo:
- η's examples cannot be run or measured;
- an item's trigger is met but the PRD reserves that item's ruling to Leo;
- Leo has ruled on 8500 directly since 2026-11-03.

## #8519: standing rule

Leo's ruling of 2026-11-03, verbatim: "the pain is remembering (or re-deciding) effort, so only
fold/remove truly redundant calls for my attention." Task 9751, filed under that ruling, routes
X8a's DELEGATE gates to the escalation watcher under a standing rule; X8a classes 8519 DELEGATE. A
session spawned for this gate is pre-authorised under that ruling to apply the rule below.

Rule (X8a): propose the reading that extends Leo's INV-SF-4 doctrine
(`docs/legibility/design-invariants.md`, ruled 2026-08-26) to value cells consistently. The
doctrine's own words bind:
- "Plain `reify check` fails on unexpected causes";
- "A newly discovered vacuity class is closed by giving it a typed cause — never by widening
  "expected"".

Bring the inputs the gate lists: the then-current `UndefCause` variants; the status of 5419, 5420, 6970
and 5973; and a root-undef count by cause over the tracked `.ri` corpus. Record the proposal in
8519's details and file the implementing tasks, held with `add_dependency(task, 10510)` if they touch
files listed in `docs/notes/old-evaluation-core-hold.toml`. Then `resolve_issue(action='resume')`.

Escape rows that still page Leo:
- the proposal conflicts with an existing ruling. That includes any reading that amends the INV-SF-4
  text or makes the value-cell half opt-in (the gate's alternative B);
- Leo has ruled on 8519 directly since 2026-11-03.

## Not converted

- **7029**: cancelled 2026-11-19, with its FOLD twin 8456. It cannot page.
- **8857**: cancelled 2026-11-26 by the old-core held-task review Leo approved. It cannot page.
- **8411**: held by Leo's 2026-12-02 ruling, "Hold all of it" (its `metadata.x_ruling`). Task 10611
  details §F.3 owns its disposition: π's old-engine timing baseline, which a predicate would read, is
  void after the switch.
- **7700**: fired 2026-12-09T12:06Z as esc-7700-1, pending with Leo. The watcher's triage found X8a's
  rule cannot run:
  - the reify tree-tier data is zero (reify's config has no `verify_cache` block, so `cache_mode` is
    off on every event);
  - the DF seam section is stale after reify 9112 and 7424 as landed;
  - DF's side of the seam does not exist.
  Those are exactly the would-be rule's escape rows, so the page is not redundant. How the gate is
  re-shaped is Leo's choice (options a/b/c on esc-7700-1).
- **9617**: Leo ruled it directly on 2026-12-02 (defer), 2026-12-06 (a timer-only window, which the
  watcher ran; inconclusive) and 2026-12-08 (esc-9617-2). The 12-08 ruling, in 9617's details: "When
  #11508 lands, this gate escalates again. The re-run is then the same runbook, a 24 h timer-only
  GC-off window, unless Leo chooses otherwise", and "offer the both-arms-off variant (needs an
  orchestrator restart) alongside". The next page is one Leo asked for. X8a's runbook, which stops
  both GC arms, also contradicts his 12-06 timer-only ruling.

## Applying the record writes

Leo's ruling of 2026-11-03, verbatim: "the pain is remembering (or re-deciding) effort, so only
fold/remove truly redundant calls for my attention." Task 9751's DELIVERABLE line, verbatim:
"DELIVERABLE per gate: the converted predicate script (committed, executable, with a unit test per
docs/task-authoring.md section 5/6 contracts) or the standing-rule text recorded on the gate's task
so the watcher applies it." A session spawned for task 9751's carrier gate is pre-authorised under
that ruling to apply the writes below, and only these.

Dispatched agent roles cannot write these records from the task branch, and the records must not
point at a script or note that is not yet on main. So a pre-authorised session applies them after
9751 lands.

For each gate, in this order: 5254, 7087, 8500, 8519.
1. Read it with `mcp__fused-memory__get_task`. Skip it, and report why, if its status is not
   `pending`, or if it has a pending escalation carrying a Leo-facing question the write would
   pre-empt (`mcp__escalation__get_task_escalations(task_id, status='pending')`).
2. Write it with one `mcp__fused-memory__update_task` call: `metadata` as below,
   `metadata_mode='merge'`, `description` = the template paragraph below, a blank line, then the
   description just read, unchanged, and `expected_text_fp` = the `task_text_fp` just read. On
   `TaskTextBaseStale`, re-read and recompose once.
3. Re-read it with `get_task` and confirm the metadata and the description's first paragraph.

Metadata:
- **5254**: `{"before_done": <the record in §"#5254: predicate", copied verbatim>,
  "always_escalates": false}`. First confirm that
  `git -C /home/leo/src/reify ls-files -s scripts/check-merge-verify-cpu-program.py` shows mode
  `100755` on main. `update_task` does not validate `before_done`, so check these fields against the
  record before writing.
- **7087**, **8500**, **8519**: `{"x_preauthorised_spawn": {"ruled_by": "human", "ruled_on":
  "2026-11-03", "ruling_ref": "docs/notes/human-gates-x8a-conversions.md::#<id>: standing rule",
  "prompt_from": "description"}}`, with `<id>` the gate's own id.

Description templates, verbatim, with `<id>` the gate's own id:
- 7087, 8500, 8519: "PRE-AUTHORISED SPAWN (task 9751; Leo's 2026-11-03 ruling): read
  docs/notes/human-gates-x8a-conversions.md §'#<id>: standing rule' at main HEAD and act on it. It
  replaces the original text's 'escalate to Leo and stop'; the original text below stays as context.
  On success resolve this gate's escalation with resolve_issue(action='resume'); otherwise leave it
  pending and write result.md with action_needed naming the escape row that fired."
- 5254: "CONVERTED TO A PREDICATE (task 9751): the before_done predicate in metadata replaces
  'escalate_blocker to Leo'; it pages Leo only on a non-zero exit. See
  docs/notes/human-gates-x8a-conversions.md §'#5254: predicate'."

Never write to 7700 or 9617.
