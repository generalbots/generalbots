-- #3248 — rollback of the OKR grading table. Derived scores keep working:
-- without the table the API simply has no override and no pinned grade.
DROP TABLE IF EXISTS okr_objective_grades;
