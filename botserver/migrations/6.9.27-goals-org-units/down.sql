-- #3251 — rollback the organization units and membership.
--
-- The objective columns added by 6.9.25 are untouched: they are useful without
-- the registry (an objective keeps its level and its unit ids). Dropping the
-- members table first removes the foreign key it holds on the units table.
DROP TABLE IF EXISTS okr_org_unit_members;
DROP TABLE IF EXISTS okr_org_units;
