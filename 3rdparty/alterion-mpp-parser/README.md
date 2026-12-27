<div align="center">
    <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.png">
        <img alt="Alterion Logo" src="assets/logo-dark.png" width="400">
    </picture>
</div>

<div align="center">

# alterion-mpp-parser

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange?style=flat&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Status](https://img.shields.io/badge/status-pre--release-yellow)](#status)

_A reader and writer for Microsoft Project `.mpp` files, written from the on-disk format. No Project install, no COM, no Java._

</div>

---

## What it does

Opens a `.mpp` and hands back a plain data model. The format is not documented by
Microsoft, so this is written from the structure of the files themselves.

```rust
let plan = alterion_mpp_parser::read("refit.mpp")?;
for task in plan.ordered_tasks() {
    println!("{:?} {:?}", task.id, task.name);
}
alterion_mpp_parser::write(&plan, "refit-copy.mpp")?;
let bytes = alterion_mpp_parser::to_bytes(&plan)?;
```

- **Project properties**: title, author, company, start and finish, minutes
  per day and per week, and the name of the project calendar.
- **Calendars**: base calendars, resource calendars, the working week,
  exceptions and work weeks.
- **Tasks** with outline level, names, notes, start and finish, durations,
  percent complete, constraints, deadlines, and the summary, milestone and
  manual scheduling flags.
- **Dependencies** with their kind (FS, SS, FF, SF) and lag.
- **Resources** (name, initials, group, maximum units, calendar) and
  **assignments** (task, resource, units).
- **MPP14** (Project 2010 and later). Earlier generations are recognised and
  named so a caller can suggest exporting XML instead.

Everything degrades to "no value" rather than panicking on input it does not
recognise: a plan that opens with some columns blank beats one that refuses to
open at all.

---

## How the format is laid out

A `.mpp` is an OLE Compound File: a small filesystem of storages and streams.
That outer container is documented as MS-CFB and is handled by the `cfb` crate.
Everything inside is Microsoft's own layout.

`\x01CompObj` in the root names the generation, `MSProject.MPPxx`. The project
data then lives in a storage whose name is a right-aligned number, so MPP14
keeps its tables under `/   114`. Each table is the same five streams:

| Stream      | Holds                                                       |
| ----------- | ----------------------------------------------------------- |
| `FixedMeta` | one small record per row, giving its identifier and size    |
| `FixedData` | rows of fixed-width fields: numbers, dates, flags           |
| `VarMeta`   | an index from (row, field) to an offset in `Var2Data`       |
| `Var2Data`  | the variable-width values, mostly UTF-16 text               |
| `Props`     | a key to value table, including the table's **field map**   |

Which byte of a fixed record holds which field is not constant between releases
of Project, so the file carries its own field map. This reader reads that map
rather than hard-coding offsets, which is what lets one implementation cope with
files written by different versions.

Dates are days where 1 is 1984-01-01 (day 0 is 1983-12-31), paired with tenths of a minute into the day. Durations and link lag are in tenths
of a minute. Password-protected files have their streams obfuscated with a
single-byte XOR taken from the root properties; files needing a password to
*read* are reported rather than guessed at.

---

## Status

Validated against a real plan written by Project 2016: 242 tasks, 287
dependencies, 7 resources and 181 assignments, with task order, identifiers,
names, outline levels, durations, start and finish dates all internally
consistent. Unit tests cover the container, the block layouts, the properties
table, the field map, the timestamp encoding and the delete flags.

Every parser degrades to "no value" rather than panicking on input it does not
recognise: a plan that opens with some columns blank beats one that refuses to
open at all.

Two things are worth knowing about how Project writes these files, because both
produce junk rows if you ignore them:

* **Deleted records stay in the stream.** A deleted task, dependency, resource
  or assignment keeps its record and is marked only by a flag word in the
  metadata. Reading them back gives rows with no name, no dates, and positions
  already taken by rows that still exist. They are skipped here.
* **Record widths are per table.** The metadata item is 47 bytes for tasks, 37
  for resources and 10 for dependencies, so the width is derived from the record
  count the header declares rather than assumed.

Version 0.2 corrected three things the reader got wrong on real files: the
variable data index is a 24 byte header followed by (row, offset, key)
entries, not a 32 byte header with the key first, which had every text value
labelled with the key before it; two assignments on the same task were read
as the same record; and the root properties are `Props14`, not `Props114`, so
password protection was never detected. Notes are RTF and are now returned as
plain text.

---

## Writing

`write` and `to_bytes` produce an MPP14 file laid out the way Project 2016
lays one out. What has been checked, and how:

| Part | Checked against |
| ---- | --------------- |
| Storage and stream tree under `/   114`, root streams, compound file version | Identical to the reference file, views aside |
| Record widths and metadata item widths of every table | The reference file |
| Every field map entry written: offset, location, kind, size | The reference file, entry by entry |
| Project property keys written | Each one exists in the reference file |
| Summary and milestone flags | Bits that agree with every row of the reference file |
| Everything written, read back | This crate's reader only, in `tests/roundtrip.rs` |

**Not verified against Microsoft Project at all.** Nothing here can run
Project, so whether Project 2016 or later opens these files is untested. In
particular:

* **Views are not written.** Project keeps views, tables, filters and groups
  under `/   214`. A file without them may open with Project's defaults or
  may be refused; this is the largest unknown.
* **The calendar data layout is inferred.** The reference file holds only a
  calendar left at Project's defaults. The layout used for explicit hours,
  exceptions and work weeks is this crate's own extension of that shape (see
  `src/calendar_data.rs`) and may not be what Project expects.
* **Manual scheduling** is written to a bit chosen because the reference file
  leaves it clear, not because Project is known to read it there.
* **Only the fields listed above are written.** Costs, rates, baselines,
  work and actuals, custom fields, outline codes and the field map entries
  for everything else are left out. Fields that share a record are zero or
  "no date".
* **Summary text is code page 1252.** Title, author and company are also kept
  in full in the project properties.

Not yet done:

* **Older generations.** Only MPP14 is read. MPP9 and MPP12 are recognised and
  named so a caller can suggest exporting XML instead.
* **Password-protected files.** Detected and reported, not opened.

Only one real file has been tested against so far, so files from Project 2010
and 2013 in particular may still hold surprises. Contributions of test files
are welcome.

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Open an issue before writing code.

Test files are the most valuable contribution here. The format varies between
releases and only a limited number of real plans have been tested against.

## Security

See [SECURITY.md](SECURITY.md). Report vulnerabilities privately, never in a
public issue or merge request.

## License

[Apache-2.0](LICENSE).

This is an independent implementation written from the format's structure. It is
not derived from MPXJ or any LGPL codebase, and shares no code with them.
