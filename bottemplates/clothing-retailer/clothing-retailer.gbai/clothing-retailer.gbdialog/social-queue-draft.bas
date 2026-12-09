' social-queue-draft.bas — AutoTask: weekly Social queue draft (#3229)
'
' Bound to the key result "Approved campaign posts" (target 12, forward).
' Runs weekly (cron `0 16 * * 5`, America/Sao_Paulo, held by the goal run).
'
' The automation DRAFTS. It never publishes: this file does not call `POST TO`
' (the only publishing keyword) and it writes every row with
' status = pending_approval. A human approves a draft with the `approve-post`
' tool; that is what moves the season's approved-posts counter, and therefore
' this key result, on the next checkpoint.
'
' That split is the point of the vertical: the machine does the labour, a person
' owns the brand's public voice.

DESCRIPTION "Weekly Social queue draft: writes three posts for the week as pending approval. Never publishes without a human."

season_name = "Summer 2027"
line_break = "\n"
today = LEFT(NOW_STR(), 10)

seasons = FIND "retail_season", "name=" + season_name
IF COUNT(seasons) = 0 THEN
    THROW("social queue draft cannot read retail_season for '" + season_name + "'. Run the seed-demo tool first.")
END IF
season = seasons[0]

skus = FIND "retail_sku", "season_name=" + season_name + " LIMIT 200"
IF COUNT(skus) = 0 THEN
    THROW("social queue draft found no retail_sku rows for '" + season_name + "'. Run the seed-demo tool first.")
END IF

bought = 0
sold = 0
best_sold = -1.0
best_size = ""
out_of_stock = 0
last_size_price = 0

FOR EACH row IN skus
    bought = bought + VAL(row.units_bought)
    sold = sold + VAL(row.units_sold)
    IF VAL(row.units_sold) > best_sold THEN
        best_sold = VAL(row.units_sold)
        best_size = STR(row.sku) + " size " + STR(row.size)
        last_size_price = VAL(row.unit_price)
    END IF
    IF VAL(row.on_hand) <= VAL(row.reorder_point) THEN
        out_of_stock = out_of_stock + 1
    END IF
NEXT

IF bought <= 0 THEN
    THROW("social queue draft: season '" + season_name + "' carries units_bought = 0, so there is nothing to say about it.")
END IF

pct = (sold / bought) * 100
pct_1dp = CDBL(ROUND(pct * 10)) / 10.0
target = VAL(season.sell_through_target)
gap = target - pct_1dp

body_one = "Summer collection update: " + STR(pct_1dp) + "% of the buy has found a home. Still " + STR(gap) + " points to go before the season closes — the full-price rail is where the good sizes are."
body_two = "Best seller this week: " + best_size + " at " + STR(last_size_price) + " BRL. " + STR(out_of_stock) + " size(s) are on their last units, so the fit guide is worth a look before the weekend."
body_three = "Behind the rail: our team restocks the best sellers daily and publishes what is left every Friday. Reserve your size and collect it in store the same day."

SAVE "retail_post", #{"id": "post-" + season_name + "-" + today + "-1", "season_name": season_name, "channel": "instagram", "body": body_one, "scheduled_for": LEFT(DATEADD(today, 3, "day"), 10), "status": "pending_approval", "approved_by": "", "approved_at": "", "created_at": NOW_STR()}
SAVE "retail_post", #{"id": "post-" + season_name + "-" + today + "-2", "season_name": season_name, "channel": "instagram", "body": body_two, "scheduled_for": LEFT(DATEADD(today, 5, "day"), 10), "status": "pending_approval", "approved_by": "", "approved_at": "", "created_at": NOW_STR()}
SAVE "retail_post", #{"id": "post-" + season_name + "-" + today + "-3", "season_name": season_name, "channel": "whatsapp", "body": body_three, "scheduled_for": LEFT(DATEADD(today, 7, "day"), 10), "status": "pending_approval", "approved_by": "", "approved_at": "", "created_at": NOW_STR()}
drafts = 3

approved = VAL(season.approved_posts)

report = "Social queue draft — " + today + line_break
report = report + "Drafts written: " + STR(drafts) + " (status pending_approval — nothing was published)" + line_break
report = report + "Angle 1 (" + LEFT(DATEADD(today, 3, "day"), 10) + "): sell-through at " + STR(pct_1dp) + "%" + line_break
report = report + "Angle 2 (" + LEFT(DATEADD(today, 5, "day"), 10) + "): best seller " + best_size + line_break
report = report + "Angle 3 (" + LEFT(DATEADD(today, 7, "day"), 10) + "): daily restock promise" + line_break
report = report + "Approved posts for the season: " + STR(approved) + " — approve a draft with the approve-post tool"

PRINT report

RETURN report + line_break + "{\"value\": " + STR(approved) + "}"
