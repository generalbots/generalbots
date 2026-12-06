' tables.bas — storage for the clothing-retailer launch pack (#3229)
'
' This is a SPECIAL file: the compiler parses every TABLE block at compile time
' and creates/updates the schema before any other script of the bot compiles, so
' the AutoTask programs can rely on the tables existing.
'
' Local rules this file follows, learned from the keyword implementations:
'
'   * `id` is a VARCHAR the program supplies. BASIC has no UUID generator and
'     the generated CREATE TABLE carries no column DEFAULT, so an insert that
'     omits `id` fails. A natural key also makes SAVE an upsert: re-running
'     `seed-demo` converges instead of duplicating rows.
'   * Timestamps that a program subtracts are VARCHAR in `YYYY-MM-DD HH:MM:SS`
'     (written with NOW_STR()), so DATEDIFF parses them without relying on how
'     the driver renders a TIMESTAMP column.
'   * Every table that a program UPDATEs has a `status` column: UPDATE reads the
'     old and the new status to hand to table triggers.
'   * Money/percentages are declared `number(p,s)`, not `DECIMAL(p,s)`: the
'     field-type map knows "number" with a precision and builds DECIMAL(p,s).
'     "decimal" is not a mapped name and would silently become a VARCHAR.
'   * `id` is VARCHAR(64+) on purpose: ids are natural keys such as
'     `season-summer-2027|SUM-DRS-001|P`.

TABLE retail_season
    id VARCHAR(64) KEY
    name VARCHAR(120)
    status VARCHAR(20)
    units_bought INTEGER
    sell_through_target number(6,2)
    approved_posts INTEGER
    owner_phone VARCHAR(40)
    owner_email VARCHAR(160)
    ends_on VARCHAR(10)
    created_at TIMESTAMP
END TABLE

TABLE retail_sku
    id VARCHAR(120) KEY
    season_name VARCHAR(120)
    sku VARCHAR(60)
    size VARCHAR(10)
    units_bought INTEGER
    units_sold INTEGER
    full_price_units INTEGER
    on_hand INTEGER
    reorder_point INTEGER
    unit_price number(10,2)
    updated_at TIMESTAMP
END TABLE

TABLE retail_post
    id VARCHAR(160) KEY
    season_name VARCHAR(120)
    channel VARCHAR(30)
    body TEXT
    scheduled_for VARCHAR(10)
    status VARCHAR(24)
    approved_by VARCHAR(160)
    approved_at TIMESTAMP
    created_at TIMESTAMP
END TABLE

TABLE retail_alert
    id VARCHAR(160) KEY
    program VARCHAR(60)
    kind VARCHAR(30)
    subject VARCHAR(200)
    status VARCHAR(20)
    opened_at VARCHAR(20)
    closed_at VARCHAR(20)
    hours_open INTEGER
END TABLE
