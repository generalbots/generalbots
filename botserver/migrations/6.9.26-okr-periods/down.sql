-- #3250 — reversing the period registry. Every objective, key result and
-- check-in is untouched by the rollover (it only ever inserts new rows), so
-- dropping the three tables leaves the goals data exactly as it was before.
DROP TABLE IF EXISTS okr_period_rolls;
DROP TABLE IF EXISTS okr_objective_carry;
DROP TABLE IF EXISTS okr_periods;
