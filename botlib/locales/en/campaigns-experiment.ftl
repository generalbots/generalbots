# =============================================================================
# General Bots — en — Campaign experiment (#4100)
#
# Reproducible A/B split with a no-contact holdout and its outcome comparison.
# Placeholders use the same literal {name} form as the other campaigns-* keys.
# =============================================================================

campaigns-experiment-title = A/B split with holdout
campaigns-experiment-hint = Group membership comes from the frozen eligible list and a versioned order, so refreshing the same list keeps every contact in place.
campaigns-experiment-enable = Plan a controlled A/B split
campaigns-experiment-allocation = Allocation (%)
campaigns-experiment-weight-a = Variant A
campaigns-experiment-weight-b = Variant B
campaigns-experiment-weight-holdout = No contact (holdout)
campaigns-experiment-variant-b-subject = Variant B subject
campaigns-experiment-variant-b-body = Variant B message body
campaigns-experiment-metric = Conversion event
campaigns-experiment-window = Conversion window (hours)
campaigns-experiment-refresh = Refresh preview
campaigns-experiment-version = Plan {version} · {a}/{b}/{holdout} split
campaigns-experiment-metric-definition = Conversion: {event} within {hours} h of the first send.
campaigns-experiment-status-off = Turn the split on to plan groups. Nothing is sent from this panel.
campaigns-experiment-status-idle = Pick a saved list to freeze the eligible set.
campaigns-experiment-status-loading = Freezing the eligible set…
campaigns-experiment-status-weights = Weights must add up to 100 with all three groups above zero.
campaigns-experiment-status-variant = Add variant B content before saving the experiment.
campaigns-experiment-status-refresh = Refresh the A/B preview before saving.
campaigns-experiment-status-stale = A variant, weight or metric changed. Refresh the preview to re-allocate.
campaigns-experiment-status-drift = The frozen list has {frozen} eligible contacts but the live preview has {preview}. Refresh the list before allocating.
campaigns-experiment-status-denied = Not authorized to read this list. The split stays blocked.
campaigns-experiment-status-unavailable = List membership is unavailable. The split stays blocked.
campaigns-experiment-status-ready = {eligible} eligible contacts split into A, B and the holdout; {excluded} excluded by consent.
campaigns-experiment-group-a = Group A
campaigns-experiment-group-b = Group B
campaigns-experiment-group-holdout = No contact
campaigns-experiment-table-caption = Planned split of the frozen eligible set
campaigns-experiment-col-group = Group
campaigns-experiment-col-assigned = Assigned
campaigns-experiment-col-share = Share
campaigns-experiment-col-sent = Sent
campaigns-experiment-col-conversions = Conversions
campaigns-experiment-col-rate = Conversion rate
campaigns-experiment-col-interval = 95% interval
campaigns-experiment-col-opens = Opens
campaigns-experiment-outcomes-title = Outcomes
campaigns-experiment-outcomes-empty = No outcomes yet. The comparison appears after the observation window closes.
campaigns-experiment-outcomes-caption = Conversions by group, with assigned contacts as the denominator
campaigns-experiment-not-measurable = Not measurable without a send
campaigns-experiment-verdict-no-outcomes = No outcomes loaded; no winner can be declared.
campaigns-experiment-verdict-window = Observation window incomplete: {observed} of {required} h. No winner yet.
campaigns-experiment-verdict-insufficient = Insufficient sample size: {deficit} more contacts needed per arm. No winner yet.
campaigns-experiment-verdict-b-wins = Variant B is ahead by {diff} percentage points (95% interval {low} to {high}).
campaigns-experiment-verdict-a-wins = Variant A is ahead by {diff} percentage points (95% interval {low} to {high}).
campaigns-experiment-verdict-no-difference = The difference is within the noise (95% interval {low} to {high}). No winner.
campaigns-experiment-verdict-lift = The holdout confirms {diff} percentage points of incremental lift (95% interval {low} to {high}).
campaigns-experiment-verdict-no-lift = No incremental lift over the holdout (95% interval {low} to {high}).
campaigns-experiment-verdict-no-incremental = No incremental lift over the holdout, so neither variant can be declared a winner (95% interval {low} to {high}).
campaigns-experiment-stale = This plan changed since the reviewed version {version}. Refresh and review it again before publishing.
campaigns-experiment-roster-drift = The eligible set moved since the reviewed plan. A launched plan keeps its frozen membership; review this new revision.
campaigns-experiment-blocked-publish = The A/B plan is not current. Refresh the preview and save the campaign before publishing.
