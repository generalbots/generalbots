# Plan JSON import (#3996) — validation, confirmation and rejection copy.
plan-import-error-read = That file could not be read. Choose it again.
plan-import-error-json = That file is not valid JSON. Choose the corrected file and try again.
plan-import-error-tasks = The plan file must contain a tasks list. Choose the corrected file and try again.
plan-import-error-task = Task {index} cannot be imported: {reason}. Fix it and choose the file again.
plan-import-reason-shape = it is not a task object
plan-import-reason-title = it has no title
plan-import-reason-id = its identifier is missing or duplicated
plan-import-reason-dates = its start or end date is not a valid date
plan-import-reason-range = its end date is before its start date
plan-import-reason-progress = its progress is not a number from 0 to 100
plan-import-reason-status = its status is not one of the board columns
plan-import-reason-priority = its priority is not a known priority
plan-import-reason-lists = its tags or dependencies are not lists
plan-import-confirm = Import {count} task(s)? This replaces the current plan and its {current} task(s). Cancel keeps the current plan.
plan-import-confirm-title = Replace the current plan?
plan-import-cancelled = Import cancelled. The current plan was kept.
