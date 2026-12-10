# TABLE 🟡 BETA

`TABLE ... END TABLE` is a compile-time declaration in `tables.bas`. It defines
the bot's tables; it is not a runtime keyword you call from a tool.

## Syntax

```basic
TABLE Contacts
    Id number key
    Name string(150)
    Email string(255)
    Created datetime
END TABLE
```

The compiler parses the block and creates or updates the table in the bot's
database. `tables.bas` is special: it is processed at compile time and must
never be invoked with `CALL`.

## Field syntax

| Form | Meaning |
|---|---|
| `name string(n)` | `VARCHAR(n)` |
| `name number` | integer |
| `name number(n)` | big integer |
| `name number(n,p)` | decimal |
| `name double` | double precision |
| `name date` / `datetime` | date / timestamp |
| `name boolean` | boolean |
| `name text` | text |
| `name guid` | UUID |
| `... key` | primary key |
| `... references Other` | foreign key |

## Limits

- This is PostgreSQL DDL generated for the bot database. The old page's
  `conn-{name}-Driver` matrix (MySQL, MariaDB, MSSQL) is not part of the current
  `tables.bas` compiler.
- Column and table names are identifiers, not user input. Do not build them from
  conversation data.
- Changing a table definition is a schema change; review the generated SQL and
  the migration path before shipping it.
- `TABLE` is not a query keyword. Use `FIND`, `GET`, `INSERT`, `UPDATE` or
  `SAVE` at runtime.

Implementation: `botserver/crates/botbasic_compiler/src/save_conversion/process_tables_bas.rs`.

See also [the generated data reference](./generated/data.md) and the
[models and database](/dev/en/05-data/models-and-database.html) page.
