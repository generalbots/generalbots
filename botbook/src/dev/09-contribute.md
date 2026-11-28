# Contribute

Part of [Dev](./index.md). Work in this repository is traceable: a sentence
that cannot be verified against a file is removed, not softened. The workflow
below follows the repository agent instructions and
[Instructions for Logging Issues](../12-ecosystem-reference/contributing-guidelines.md).

## One change, one issue

| Step | What to do | Evidence to leave |
|---|---|---|
| Open a tracking issue | State the scope and the numbers you measured. | Issue body with paths and counts. |
| Locate the authority | Read the source named in this guide: crates, keyword directories, route directories, registry or `botschema`. | `file:line` in the issue comment. |
| Write from the source | Treat existing prose as the thing under review, not as a source. | Diff that cites the authority. |
| Run the guards | All guards from the repository root, including the generated-reference `--check` modes. | Command output. |
| Inspect the rendered page | Build the book and open the pages you changed; check titles, headings and artwork. | Rendered page check. |
| Close the issue | Only when the evidence is attached. | Per-criterion table with observed result. |

Code agents leave changes in the working tree; the driver commits after the
checks pass. Commits are split by area and carry the measured numbers in the
message. Plans, roadmaps and status tables live in issues, never in `botbook/`.

## Non-negotiables

| Rule | Scope |
|---|---|
| Zero clippy warnings; fix the cause, no `#[allow]`. | Rust code |
| No `unwrap` / `expect` in production paths; files under 450 lines. | Rust code |
| `table!` / `joinable!` only in `botschema`; migrate first, then declare, then re-export. | Database |
| No invented endpoint, keyword, flag or internal detail. | Documentation |
| No generated page edited by hand. | Documentation |
| No CDN, external font or ad-hoc color; `--id-*` tokens only; every string in all locale catalogs. | UI |
| Browser-only verification for web-facing work, one short action per script. | UAT |

The full check list is in [Quality](./07-quality.md). The
[generated references](./08-reference.md) are the tables your change must keep
in sync; [Architecture](./01-architecture.md) names the edit sites.

## Related

- [Architecture](./01-architecture.md)
- [Dev index](./index.md)
