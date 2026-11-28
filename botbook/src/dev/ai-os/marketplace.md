# Skills Marketplace

The marketplace distributes installable skill packages; it does not replace the curated skills that ship in the repository.

![The developer build path](../../assets/guides/dev-map.svg)

| Item | Detail |
|---|---|
| Package | `.gbskill` bundle: manifest, `.bas` scripts, prompts and declared permissions |
| Catalog | `GET /api/marketplace/skills`, `GET /api/marketplace/skills/{slug}` — no authentication |
| Publishing | Restricted to an administrator or the owning organization |
| Installation | Copies the package into the target bot's Drive bucket and records the install |
| Uninstall | Removes only the files the install added |
| Seed | Ten starter skills are created on first boot |

## Storefront

The page at `/marketplace` is readable anonymously. Installing asks the person
to sign in and shows the permission consent card before applying the package.

## Limits

- A package can declare permissions, but installation still goes through the
  consent gate; publishing does not bypass it.
- The [skills catalog](./skills-catalog.md) is generated from `botskills/**/SKILL.md`
  and is the authority for the curated skills. This page describes only the
  package format and the marketplace endpoints.

## Related

- [Skills Catalog](./skills-catalog.md) — the generated curated-skill list.
- [Consent System](./consent.md) — the gate shown when installing.
