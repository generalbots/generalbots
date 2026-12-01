-- #3096 — drop the translation workspace tables.
--
-- The snapshot tables go first: a version's segments reference the version, and
-- a version references the draft. Drafts cascade their own segments, and the
-- glossaries cascade their own terms.

DROP TABLE IF EXISTS translation_version_segments;
DROP TABLE IF EXISTS translation_versions;
DROP TABLE IF EXISTS translation_segments;
DROP TABLE IF EXISTS translation_spend;
DROP TABLE IF EXISTS translation_terms;
DROP TABLE IF EXISTS translation_glossaries;
DROP TABLE IF EXISTS translation_jobs;