' sell-through-weekly.bas — AutoTask: weekly sell-through check-in (#3229)
'
' Bound to the key result "Summer collection sell-through" (target 80%).
' The schedule is NOT in this file: a goal run stores its own cron
' (`0 8 * * 1`, time zone America/Sao_Paulo) and the runner fires it. A
' SET SCHEDULE here would add a second, competing scheduler (#3225), so this
' file stays a plain program that a checkpoint executes.
'
' Output contract (#3223): what the program returns is the checkpoint value.
' The engine parses `{"value": <number>}` (a bare number also works), writes a
' `source=auto` check-in and records the rest of the text as the run's last
' output, which is what the Runs tab shows the owner.
'
' Read path: FIND on the bot's own tables (tables.bas). A missing or empty read
' is a hard failure with a readable reason, never a silent zero.

DESCRIPTION "Weekly sell-through check-in: reads the season rows and reports the share of the buy already sold."

season_name = "Summer 2027"
line_break = "\n"

seasons = FIND "retail_season", "name=" + season_name
IF COUNT(seasons) = 0 THEN
    THROW("sell-through check-in cannot read retail_season for '" + season_name + "'. Run the seed-demo tool first; if the table stays empty, FIND is not seeing the bot database.")
END IF
season = seasons[0]

skus = FIND "retail_sku", "season_name=" + season_name + " LIMIT 200"
IF COUNT(skus) = 0 THEN
    THROW("sell-through check-in found no retail_sku rows for '" + season_name + "'. Run the seed-demo tool first.")
END IF

bought = 0
sold = 0
full_price = 0
on_hand = 0
out_of_stock = 0

FOR EACH row IN skus
    bought = bought + VAL(row.units_bought)
    sold = sold + VAL(row.units_sold)
    full_price = full_price + VAL(row.full_price_units)
    on_hand = on_hand + VAL(row.on_hand)
    IF VAL(row.on_hand) <= 0 THEN
        out_of_stock = out_of_stock + 1
    END IF
NEXT

IF bought <= 0 THEN
    THROW("sell-through check-in: season '" + season_name + "' carries units_bought = 0, so there is nothing to measure.")
END IF

pct = (sold / bought) * 100
pct_1dp = CDBL(ROUND(pct * 10)) / 10.0
target = VAL(season.sell_through_target)
gap = target - pct_1dp

report = "Sell-through check-in — " + season_name + line_break
report = report + "Buy " + STR(VAL(season.units_bought)) + " units · sold " + STR(sold) + " · on hand " + STR(on_hand) + line_break
report = report + "Sell-through " + STR(pct_1dp) + "% against a " + STR(target) + "% target (" + STR(gap) + " points to go)" + line_break
report = report + "Full-price units " + STR(full_price) + " of " + STR(sold) + " sold" + line_break
report = report + "SKUs at zero on hand right now: " + STR(out_of_stock)

PRINT report
PRINT "value: " + STR(pct_1dp)

RETURN report + line_break + "{\"value\": " + STR(pct_1dp) + "}"
