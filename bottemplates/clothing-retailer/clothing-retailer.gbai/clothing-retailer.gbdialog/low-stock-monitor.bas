' low-stock-monitor.bas — AutoTask: daily low-stock monitor (#3229)
'
' Bound to the key result "Low-stock alerts resolved same day" (target 100%,
' forward scoring). It is deliberately NOT the inverse "Stock-out hours" key
' result: a goal run marks itself complete when `value >= target`, and an
' inverse key result has target 0, so every successful checkpoint would close
' the run after its first tick. Hours at zero stay a human/BI reading.
'
' Runs daily (cron `30 7 * * *`, America/Sao_Paulo, held by the goal run).
'
' What one checkpoint does, in order:
'   1. reads the season and its SKU rows;
'   2. opens one `retail_alert` row per size that reached its reorder point and,
'      the first time only, creates the restock Task the store floor works from;
'   3. closes the alerts whose size is back above the reorder point, freezing
'      when it happened;
'   4. messages the store owner on WhatsApp (BROADCAST, one recipient) — skipped
'      when the season row carries no phone number, which is the case on a fresh
'      demo org until the owner fills it in;
'   5. returns the share of closed alerts that were closed the same day they
'      opened, which is the key-result value.
'
' Failure policy (#3225/#3226) is the goal run's, not this file's: the run keeps
' its consecutive-failure budget (max_failures) and pauses itself when the
' program keeps failing, so a broken feed never retries forever.
'
' The UPDATE filter is `column=value` with a BARE value: the engine escapes and
' quotes the value itself, so `id='…'` would be read literally and match no row.

DESCRIPTION "Daily low-stock monitor: opens a restock task and a WhatsApp alert for every size at or below its reorder point, closes the ones already restocked, and reports the share of alerts resolved the same day."

season_name = "Summer 2027"
program_name = "low-stock-monitor"
line_break = "\n"
no_project = ()

seasons = FIND "retail_season", "name=" + season_name
IF COUNT(seasons) = 0 THEN
    THROW("low-stock monitor cannot read retail_season for '" + season_name + "'. Run the seed-demo tool first.")
END IF
season = seasons[0]
owner_phone = STR(season.owner_phone)
owner_email = STR(season.owner_email)

skus = FIND "retail_sku", "season_name=" + season_name + " LIMIT 200"
IF COUNT(skus) = 0 THEN
    THROW("low-stock monitor found no retail_sku rows for '" + season_name + "'. Run the seed-demo tool first.")
END IF

now_text = NOW_STR()

' Sizes at or below their reorder point, and the sizes already alerted.
low_ids = ""
FOR EACH row IN skus
    IF VAL(row.on_hand) <= VAL(row.reorder_point) THEN
        low_ids = low_ids + "|" + season_name + "|" + row.sku + "|" + row.size + "|"
    END IF
NEXT

open_alerts = FIND "retail_alert", "status=open LIMIT 200"
open_ids = ""
FOR EACH alert IN open_alerts
    open_ids = open_ids + "|" + alert.id + "|"
NEXT

new_alerts = 0
restock_tasks = 0
restocked = 0

FOR EACH row IN skus
    alert_id = season_name + "|" + row.sku + "|" + row.size
    IF VAL(row.on_hand) <= VAL(row.reorder_point) THEN
        IF INSTR(open_ids, "|" + alert_id + "|") = 0 THEN
            subject = row.sku + " " + row.size + " — " + STR(VAL(row.on_hand)) + " on hand, reorder at " + STR(VAL(row.reorder_point))
            SAVE "retail_alert", #{"id": alert_id, "program": program_name, "kind": "stockout", "subject": subject, "status": "open", "opened_at": now_text, "closed_at": "", "hours_open": 0}
            CREATE_TASK "Restock " + row.sku + " " + row.size + " — " + STR(VAL(row.on_hand)) + " left, reorder at " + STR(VAL(row.reorder_point)), owner_email, "+2", no_project
            new_alerts = new_alerts + 1
            restock_tasks = restock_tasks + 1
        END IF
    END IF
NEXT

' A size that came back above its reorder point closes its alert for good.
open_alerts = FIND "retail_alert", "status=open LIMIT 200"
FOR EACH alert IN open_alerts
    IF INSTR(low_ids, "|" + alert.id + "|") = 0 THEN
        hours_at_zero = DATEDIFF(alert.opened_at, now_text, "hour")
        UPDATE "retail_alert", "id=" + alert.id, #{"status": "closed", "closed_at": now_text, "hours_open": hours_at_zero}
        restocked = restocked + 1
    END IF
NEXT

' Value: share of closed alerts that closed on the day they opened.
closed_alerts = FIND "retail_alert", "status=closed LIMIT 200"
closed_total = 0
closed_same_day = 0
FOR EACH alert IN closed_alerts
    closed_total = closed_total + 1
    IF LEFT(STR(alert.opened_at), 10) = LEFT(STR(alert.closed_at), 10) THEN
        closed_same_day = closed_same_day + 1
    END IF
NEXT

resolution = 0
IF closed_total > 0 THEN
    resolution = ROUND((CDBL(closed_same_day) * 100.0) / CDBL(closed_total))
END IF

open_now = FIND "retail_alert", "status=open LIMIT 200"
open_sizes = COUNT(open_now)

' WhatsApp leg. BROADCAST reports a per-recipient status in the messaging log and
' never aborts the checkpoint when the WhatsApp transport is not configured on
' this org: a missing provider must not cost the store its restock work.
wa_status = "skipped (no owner phone in the season row)"
IF owner_phone != "" THEN
    wa_text = "Summer collection: " + STR(open_sizes) + " size(s) at or below the reorder point. " + STR(new_alerts) + " new alert(s), " + STR(restock_tasks) + " restock task(s) created."
    BROADCAST wa_text TO [owner_phone]
    wa_status = "sent to the store owner on WhatsApp (delivery status in the messaging log)"
END IF

report = "Low-stock monitor — " + now_text + line_break
report = report + "At or below reorder point: " + STR(open_sizes) + " size(s) · new alerts: " + STR(new_alerts) + line_break
report = report + "Restock tasks created: " + STR(restock_tasks) + " · sizes back in stock: " + STR(restocked) + line_break
report = report + "Same-day resolution: " + STR(closed_same_day) + " of " + STR(closed_total) + " closed alerts (" + STR(resolution) + "%)" + line_break
report = report + "WhatsApp to the store owner: " + wa_status

PRINT report

RETURN report + line_break + "{\"value\": " + STR(resolution) + "}"
