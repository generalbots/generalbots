# Goal Runs

A **goal run** is the background work behind an objective: one bounded
checkpoint per schedule, a ledger row per attempt, and a key-result value that
only moves when the work actually produces a number.

## What a checkpoint does

1. **Claim the slot.** A run is `running`, `paused`, `stopped` or `completed`.
   The runner claims the due slot atomically (`last_slot < slot`), so two ticks
   of the same slot cannot write two check-ins.
2. **Run the work.** A real run does one of two things and never both:
   - executes a BASIC program from the bot's git-owned `.gbdialog`
     (`program_ref = tool:<name>`), or
   - resolves the key result's read-only metric source (SQL).
3. **Record the outcome.** A value-bearing success writes a check-in with
   `source=auto`; a metric source writes the same number it resolved. A failure
   stores a machine reason and leaves the key result untouched.
4. **Apply the failure budget.** A failure below `max_failures` leaves the run
   `running` so the next scheduled slot retries it; the attempt that reaches
   the budget sets `status=paused` with `reason=failure_limit`. A success resets
   the consecutive-failure count.

The runner is bounded by `MAX_CHECKPOINTS`, so no background task outlives its
budget.

## Programs are repository sources

`program_ref` resolves to `{branch}.gbdialog/{name}.bas` — the bot's ALM
repository, materialized by `git_bot_monitor`. There is no goals-private program
store:

- a reference outside `.gbdialog` is refused with `program_not_in_repo`;
- a deleted program pauses the run with `program_missing`;
- an edited program is refused with `program_stale` until the new revision is
  approved again.

The run stores the fingerprint of the approved revision in
`goal_runs.program_content_hash` (`fnv1a64:<hex>` of the authored `.bas`). **Both
creation doors write it**: the conversational approval
(`POST /api/goals/automation/approve`) and the Runs API
(`POST /api/goals/runs`) resolve the committed source at creation time. A run
with no fingerprint fails closed rather than executing an unapproved revision.

The schedule lives on the run (`interval_seconds` or five-field `cron` plus
`cron_tz`), never inside the program, so a pack program is a plain script with
no competing scheduler.

## Pause, resume and failure

`POST /api/goals/runs/:id/pause` flips the run to `paused`; the runner exits at
its next checkpoint. `POST /api/goals/runs/:id/resume` returns it to `running`
and resets `next_checkpoint_at`. `POST /api/goals/runs/:id/stop` is terminal.
`PATCH /api/goals/runs/:id/schedule` changes the cadence only while the run is
not running.

Every attempt is a row in the run ledger (`GET /api/goals/runs/:id/checkpoints`)
with `outcome`, `reason`, `value`, `duration_ms` and timestamps. The ledger is
database-backed, so a restart does not lose history.

## Conversational authoring

`goals.authorize_automation` is a chat-executable command. The model drafts a
BASIC body for an objective/key result, the server renders the exact program
with its generated header and hash, and the answer carries a
`GB-AUTOTASK-DRAFT:<base64url json>` marker. The chat client renders a consent
card with the code read-only; **Approve** posts the card's `approved_hash` to
`POST /api/goals/automation/approve`, which commits the program and binds the
run. **Edit** is a new draft (new hash); **Discard** writes nothing.

The Goals › Runs tab offers the same pipeline from a wizard for users who prefer
a form over chat. The wizard binds the consent to the exact objective and key
result on screen: switching the form to another target hides the card, and a
stale card cannot post. The consent summary names the objective, key result,
task, checkpoint schedule and requested access before approval.

## Outcomes become check-ins

A finished checkpoint is evidence, not progress. When the run's measurement
policy allows it, a value-bearing success writes one `auto` check-in; otherwise
the value waits in the outcome review (`GET
/api/goals/key-results/:id/autotask`) until the owner confirms it. Apply and
reverse are idempotent per `goal-run:<run>:<slot>` and append `review`,
`review_correction` or `review_reversal` rows to the check-in history, so an
approval is never an edit. A successful run with no measured value adds
nothing.

## Surfaces

- **Goals app → Runs** lists every run for the period's objectives with status,
  progress, checkpoints, cadence and autopilot badges (✋ manual, ⚡ running,
  ⏸ paused, ⚠ failing, ✓ completed).
- **Goals app → Dashboard** shows pace-derived status and the check-in history.
- **API** (`/api/goals/runs`, `/api/goals/automation/*`) is the source of truth
  used by agents, the Runs wizard and the launch pack demo.

## Verification

`cargo test -p botanalytics --lib goals` covers the state machine, failure
policy, schedule parsing and fingerprint gate. The launch-pack UAT runs four
programs against a real bot database and records the check-ins, the Monday
cadence and the failure/auto-pause path.

## Related Pages

- [Goals — OKR Management](../07-user-interface/apps/goals.md)
- [Clothing retailer launch pack](./clothing-retailer-launch-pack.md)
- [Adaptive Automations](./automations.md)
