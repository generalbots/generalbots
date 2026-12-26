# General Bots documentation

Use the [reference index](https://docs.generalbots.org/reference/index.html) to find API routes, BASIC keywords, database tables, connectors and configuration keys.

| Guide | Tasks |
|---|---|
| [Standard](https://docs.generalbots.org/standard/en/) | Working in suite apps |
| [Ops](https://docs.generalbots.org/ops/en/) | Installing, running and recovering a server |
| [Dev](https://docs.generalbots.org/dev/en/) | Building integrations and extending the platform |
| [Lite](https://docs.generalbots.org/lite/en/) | Chat and local files |

## Where to make a change

- Put the steps for a task in its guide under `editions/`. Keep each edited English body in `content.en.p*.json` synchronized with its entry in `toc.json`.
- Put technical details in one named Markdown file under `src/`. Register it under a subject in [SUMMARY.md](src/SUMMARY.md) and assign an owner in [absorbed.json](editions/absorbed.json). Use [guide-links.js](site/src/lib/guide-links.js) to link additional guides to that reference.
- Link to the generated catalogs for [routes](src/08-rest-api-tools/generated/README.md), [BASIC](src/04-basic-scripting/generated/index.md), [connectors](src/06-channels/connectors/index.md) and [database tables](src/12-ecosystem-reference/schema/index.md). Change the source that feeds a catalog before regenerating it.
- Keep project plans, test receipts and release checklists out of the public directory. See the [site notes](site/README.md) for legacy URLs and search.

## Build and test

From this directory, with Node, Rust and mdBook available, run the following commands.

```sh
cd site
npm ci
npm run build
npm run verify
cd ../..
bash scripts/botbook_reindex.sh
```

Astro builds the public site in `site/dist/`. The mdBook build and localized guides go into `book/`.

## Writing guidelines

Use the spelling in the registered keyword signature. For accepted aliases, link to the [registration table](src/04-basic-scripting/generated/index.md).

### Official Icons - MANDATORY

**NEVER generate icons with LLM. Use official SVG icons from `botui/ui/suite/assets/icons/`**

#### Usage in Documentation
```markdown
<!-- Reference icons in docs -->
![Chat](../botui/ui/suite/assets/icons/gb-chat.svg)

<!-- With HTML for sizing -->
<img src="../botui/ui/suite/assets/icons/gb-analytics.svg" alt="Analytics" width="24">
```

#### Required Icons
```
botui/ui/suite/assets/icons/
├── gb-logo.svg        # Main GB logo
├── gb-bot.svg         # Bot/assistant
├── gb-analytics.svg   # Analytics
├── gb-calendar.svg    # Calendar
├── gb-chat.svg        # Chat
├── gb-drive.svg       # File storage
├── gb-mail.svg        # Email
├── gb-meet.svg        # Video meetings
├── gb-tasks.svg       # Task management
└── ...
```

All icons use `stroke="currentColor"` for CSS theming.

---

### NO ASCII Diagrams - MANDATORY

**NEVER use ASCII art diagrams. ALL diagrams must be SVG.**

#### Prohibited ASCII Patterns
```
┌─────────┐    ╔═══════╗    +-------+
│  Box    │    ║ Box   ║    | Box   |
└─────────┘    ╚═══════╝    +-------+
```

#### What to Use Instead

| Instead of... | Use... |
|---------------|--------|
| ASCII box diagrams | SVG diagrams in `assets/` |
| ASCII flow charts | SVG with arrows and boxes |
| ASCII directory trees | Markdown tables |

---

### SVG Diagram Guidelines

All SVGs must support light/dark modes:

```xml
<style>
  .title-text { fill: #1E1B4B; }
  .main-text { fill: #334155; }
  
  @media (prefers-color-scheme: dark) {
    .title-text { fill: #F1F5F9; }
    .main-text { fill: #E2E8F0; }
  }
</style>
```

---

### Conversation Examples

Use WhatsApp-style HTML format for bot interactions:

```html
<div class="wa-chat">
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Hello! How can I help?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>I want to enroll</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>
```

---

## Sources

| Topic | Source |
|---|---|
| BASIC registrations | `botserver/crates/botbasic_*/src/keywords/` and `botserver/src/basic/keywords/` |
| HTTP routes | `botserver/src/main_module/routes/` and the routers in `botserver/crates/` |
| Database definitions | `botschema/src/` and `botserver/migrations/` |
| Apps and support | `botserver/src/apps/registry/` and `botserver/.product.matrix` |
| Build features | `botserver/Cargo.toml` |

See [AGENTS.md](AGENTS.md) for review guidance and [LICENSE](LICENSE) for licensing terms.
