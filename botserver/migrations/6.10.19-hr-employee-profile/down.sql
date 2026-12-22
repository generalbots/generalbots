ALTER TABLE IF EXISTS hr_employees
    DROP COLUMN IF EXISTS salary,
    DROP COLUMN IF EXISTS employment_type,
    DROP COLUMN IF EXISTS manager,
    DROP COLUMN IF EXISTS location;
