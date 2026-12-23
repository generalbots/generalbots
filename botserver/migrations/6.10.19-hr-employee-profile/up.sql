-- HR also provisions its tables lazily on installations without the module.
ALTER TABLE IF EXISTS hr_employees
    ADD COLUMN IF NOT EXISTS location TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS manager TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS employment_type TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS salary NUMERIC(14,2) CHECK (salary >= 0);
