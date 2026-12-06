' seed-demo.bas — one command that puts the demo season into the bot's data (#3229)
'
' The goal pack itself (objectives, key results, season template) is seeded by
' `botsampledata`, in the platform database. The numbers the three AutoTasks
' read are the store's own data, so they live here: one season row and ten SKU
' rows of the summer collection.
'
' Ids are natural keys (season name, season|sku), so every SAVE is an upsert and
' running this twice converges instead of duplicating. Re-running it is the
' supported way to reset the demo season to its opening state.

DESCRIPTION "Seed the demo summer season and its ten SKUs (idempotent). Re-run it to reset the demo numbers."

season_name = "Summer 2027"
season_id = "season-summer-2027"

SAVE "retail_season", #{"id": season_id, "name": season_name, "status": "active", "units_bought": 1202, "sell_through_target": 80, "approved_posts": 0, "owner_phone": "", "owner_email": "owner@loja.example", "ends_on": "2027-03-31", "created_at": NOW_STR()}

SAVE "retail_sku", #{"id": season_id + "|SUM-DRS-001|P", "season_name": season_name, "sku": "SUM-DRS-001", "size": "P", "units_bought": 67, "units_sold": 63, "full_price_units": 55, "on_hand": 4, "reorder_point": 6, "unit_price": 189.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-DRS-001|M", "season_name": season_name, "sku": "SUM-DRS-001", "size": "M", "units_bought": 73, "units_sold": 71, "full_price_units": 62, "on_hand": 2, "reorder_point": 6, "unit_price": 189.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-DRS-001|G", "season_name": season_name, "sku": "SUM-DRS-001", "size": "G", "units_bought": 196, "units_sold": 48, "full_price_units": 41, "on_hand": 148, "reorder_point": 6, "unit_price": 189.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-BLS-002|P", "season_name": season_name, "sku": "SUM-BLS-002", "size": "P", "units_bought": 125, "units_sold": 55, "full_price_units": 48, "on_hand": 70, "reorder_point": 6, "unit_price": 149.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-BLS-002|M", "season_name": season_name, "sku": "SUM-BLS-002", "size": "M", "units_bought": 150, "units_sold": 62, "full_price_units": 55, "on_hand": 88, "reorder_point": 6, "unit_price": 149.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-BLS-002|G", "season_name": season_name, "sku": "SUM-BLS-002", "size": "G", "units_bought": 194, "units_sold": 39, "full_price_units": 32, "on_hand": 155, "reorder_point": 6, "unit_price": 149.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-SKT-003|U", "season_name": season_name, "sku": "SUM-SKT-003", "size": "U", "units_bought": 58, "units_sold": 58, "full_price_units": 50, "on_hand": 0, "reorder_point": 4, "unit_price": 129.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-TOP-004|P", "season_name": season_name, "sku": "SUM-TOP-004", "size": "P", "units_bought": 106, "units_sold": 44, "full_price_units": 38, "on_hand": 62, "reorder_point": 5, "unit_price": 99.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-TOP-004|M", "season_name": season_name, "sku": "SUM-TOP-004", "size": "M", "units_bought": 117, "units_sold": 37, "full_price_units": 31, "on_hand": 80, "reorder_point": 5, "unit_price": 99.90, "updated_at": NOW_STR()}
SAVE "retail_sku", #{"id": season_id + "|SUM-TOP-004|G", "season_name": season_name, "sku": "SUM-TOP-004", "size": "G", "units_bought": 116, "units_sold": 28, "full_price_units": 24, "on_hand": 88, "reorder_point": 5, "unit_price": 99.90, "updated_at": NOW_STR()}

TALK "Season **" + season_name + "** seeded."
TALK "Buy: 1,202 units · sold: 505 (42% sell-through) · on hand: 697."
TALK "Three sizes are at or below their reorder point, so the low-stock monitor has work to do: SUM-DRS-001 P (4), SUM-DRS-001 M (2), SUM-SKT-003 U (0)."
TALK "Next: run **Check low stock now**, then **Run the Monday check-in**."

RETURN "seeded"
