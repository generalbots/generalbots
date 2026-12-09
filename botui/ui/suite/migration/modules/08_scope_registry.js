"use strict";

/* #3138 — the scope map: where an asset from the source lands on this server.
 *
 * Five scopes (calendar, contacts, knowledge, bots, settings). Every row names
 * a surface that exists in this working tree and cites the route or table plus
 * the file and line that register it, so the view cannot draw a path that is
 * not there. A scope with no way in is listed as a gap instead of being given a
 * fictional route.
 *
 * Evidence was read from the tree on 2026-12-09 (botcalendar, botcontacts,
 * botdrive, botdocs, botcore, bot_tree routes and the botschema tables); the
 * full table is in /tmp/opencode/code3138.md. The migration engine (#3124) does
 * not exist here: this module is the target map, not the engine. It reads the
 * inventory snapshot for counts and probes the real routes read-only.
 */

(function (namespace) {
  var M = namespace || {};

  function route(labelKey, label, method, path, evidence) {
    return { kind: "route", labelKey: labelKey, label: label, method: method, path: path, evidence: evidence };
  }

  function table(labelKey, label, name, evidence) {
    return { kind: "table", labelKey: labelKey, label: label, name: name, evidence: evidence };
  }

  function job(labelKey, label, name, evidence) {
    return { kind: "job", labelKey: labelKey, label: label, name: name, evidence: evidence };
  }

  function gap(labelKey, label, evidence) {
    return { kind: "gap", labelKey: labelKey, label: label, evidence: evidence };
  }

  var LIST = [
    {
      id: "calendar",
      probe: { method: "GET", path: "/api/calendar/calendars" },
      targets: [
        route(
          "migration-scope-calendar-target-calendars",
          "Calendars are created first, with name, colour and timezone",
          "POST",
          "/api/calendar/calendars",
          "botcalendar/src/ui_list.rs:251 → handlers/calendars.rs:4"
        ),
        route(
          "migration-scope-calendar-target-events",
          "Series, exceptions, attendees and reminders arrive as events",
          "POST",
          "/api/calendar/events",
          "botcalendar/src/ui_list.rs:263 → handlers/events.rs:136"
        ),
        route(
          "migration-scope-calendar-target-attendees",
          "Attendee list of one event, read back after the import",
          "GET",
          "/api/calendar/events/:id/attendees",
          "botcalendar/src/ui_list.rs:271 → invitations.rs:203"
        ),
        route(
          "migration-scope-calendar-target-share",
          "Sharing a calendar with the same people",
          "POST",
          "/api/calendar/calendars/:id/share",
          "botcalendar/src/ui_list.rs:260 → sharing.rs:5"
        ),
        table(
          "migration-scope-calendar-target-status",
          "One response status per attendee, copied as data",
          "calendar_event_attendees.status",
          "botschema/src/calendar.rs:55"
        )
      ],
      gaps: [
        gap(
          "migration-scope-calendar-gap-resources",
          "Rooms and equipment have tables only; no route reads or writes them",
          "migrations/6.1.1-01-calendar/up.sql:4,23 · no Rust reader"
        ),
        gap(
          "migration-scope-calendar-gap-delegation",
          "Delegation beyond a calendar share has no model, so a delegate map cannot be written",
          "botschema/src/calendar.rs:83 (calendar_shares only)"
        )
      ],
      warnings: [
        {
          key: "migration-scope-calendar-warn-status",
          text: "The attendee response is a free-text status column, so compare it after the import instead of assuming it round-trips."
        },
        {
          key: "migration-scope-calendar-warn-invites",
          text: "Attendees are copied as data: verify that no invitation mail left the server during the import."
        }
      ],
      verify: {
        key: "migration-scope-calendar-verify",
        text: "Open the target series, compare the exception, the attendee list and each response status."
      }
    },
    {
      id: "contacts",
      probe: { method: "GET", path: "/api/crm/contacts" },
      targets: [
        route(
          "migration-scope-contacts-target-import",
          "CSV import with email-keyed dedupe and a dry-run mode",
          "POST",
          "/api/crm/contacts/import?dry_run=true",
          "botcontacts/src/routes.rs:28 → handlers/contacts_csv.rs:92,240"
        ),
        route(
          "migration-scope-contacts-target-export",
          "CSV export, the rollback evidence for the import",
          "GET",
          "/api/crm/contacts/export",
          "botcontacts/src/routes.rs:27 → handlers/contacts_csv.rs:36"
        ),
        route(
          "migration-scope-contacts-target-list",
          "Contacts list and one contact by id",
          "GET",
          "/api/crm/contacts",
          "botcontacts/src/routes.rs:11"
        ),
        route(
          "migration-scope-contacts-target-suggestions",
          "Address book used by mail compose and calendar attendees",
          "GET",
          "/api/crm/contacts/suggestions",
          "botcontacts/src/routes.rs:15 → ui/fragments/recipient_suggestions.rs:95"
        ),
        table(
          "migration-scope-contacts-target-schema",
          "Name, phone, mobile, company, title, tags, address and notes; one email column",
          "crm_contacts",
          "migrations/6.0.7-01-people/up.sql:1-26 (email :7)"
        )
      ],
      gaps: [
        gap(
          "migration-scope-contacts-gap-lists",
          "Distribution lists exist as a table only; no route or screen creates them",
          "botschema/src/mail.rs:231 · botemail/src/schema.rs:33"
        )
      ],
      warnings: [
        {
          key: "migration-scope-contacts-warn-single-email",
          text: "The row keeps one email: a source contact with several addresses keeps the richest record and the rest are reported."
        },
        {
          key: "migration-scope-contacts-warn-no-email",
          text: "Dedupe keys on the email column, so a contact without an email is always imported as a new row."
        }
      ],
      verify: {
        key: "migration-scope-contacts-verify",
        text: "Compose a message and pick a migrated contact from the suggestion list."
      }
    },
    {
      id: "knowledge",
      probe: { method: "GET", path: "/api/files/list" },
      targets: [
        route(
          "migration-scope-knowledge-target-write",
          "Write each document under the bot's gbkb prefix on Drive",
          "POST",
          "/api/files/write",
          "routes/api_setup.rs:160 → botdrive/src/drive_handlers/transfer.rs:74"
        ),
        route(
          "migration-scope-knowledge-target-list",
          "List the bot's Drive objects to confirm what arrived",
          "GET",
          "/api/files/list",
          "routes/api_setup.rs:135 → botdrive/src/drive_handlers/list_files.rs:3"
        ),
        job(
          "migration-scope-knowledge-target-index",
          "Indexing happens on arrival, done by the drive monitor",
          "drive monitor · index_kb_file",
          "botdrive/src/drive_monitor/types/index_kb_file.rs:8 ← start_monitoring.rs:270"
        ),
        route(
          "migration-scope-knowledge-target-search",
          "Citation search that proves the document is searchable",
          "GET",
          "/api/docs/kb/search?q=",
          "botdocs/src/lib.rs:98 → handlers_api/kb_search.rs:139"
        )
      ],
      gaps: [
        gap(
          "migration-scope-knowledge-gap-bulk",
          "There is no bulk knowledge import endpoint; documents are written one object at a time",
          "grep '/api/kb' finds only RBAC prefixes, no router"
        )
      ],
      warnings: [
        {
          key: "migration-scope-knowledge-warn-index",
          text: "A document is searchable only after the monitor indexed it; a failed index is logged, not retried from this screen."
        }
      ],
      verify: {
        key: "migration-scope-knowledge-verify",
        text: "Search a phrase that only exists in the imported document and read the citation."
      }
    },
    {
      id: "bots",
      probe: { method: "GET", path: "/api/bots/list" },
      targets: [
        route(
          "migration-scope-bots-target-list",
          "Existing bots, to resolve a name collision before the first compile",
          "GET",
          "/api/bots/list",
          "routes/bot_tree/handle_bot_config_get.rs:421 → slugify_bot_name.rs:138"
        ),
        route(
          "migration-scope-bots-target-create",
          "Create the bot record",
          "POST",
          "/api/bots",
          "routes/bot_tree/handle_bot_config_get.rs:431 → :312"
        ),
        route(
          "migration-scope-bots-target-read",
          "Read the bot's configuration back",
          "GET",
          "/api/bots/:bot_id/config",
          "routes/bot_tree/handle_bot_config_get.rs:424 → :19"
        ),
        route(
          "migration-scope-bots-target-config",
          "Write the bot's configuration",
          "PUT",
          "/api/bots/config",
          "routes/bot_tree/handle_bot_config_get.rs:428 → :181"
        )
      ],
      gaps: [
        gap(
          "migration-scope-bots-gap-scripts",
          "Scripts and channel prompts are owned by the bot's ALM repository; a file pushed into Drive is archived on the next sync",
          "git_bot_monitor/materialize.rs:1 · archive.rs:15 (.gbdialog/.gbot)"
        )
      ],
      warnings: [
        {
          key: "migration-scope-bots-warn-collision",
          text: "A name collision has to be resolved by renaming before anything compiles."
        },
        {
          key: "migration-scope-bots-warn-untrusted",
          text: "Imported scripts compile with the normal sandbox permissions; review them before enabling a channel."
        }
      ],
      verify: {
        key: "migration-scope-bots-verify",
        text: "Send a smoke prompt and confirm the imported tools answer."
      }
    },
    {
      id: "settings",
      probe: { method: "GET", path: "/api/organizations/current/export" },
      targets: [
        job(
          "migration-scope-settings-target-import",
          "A config.csv dropped in the bot folder is imported once: Settings rows are copied, every other key is reported with its owner",
          "drive monitor · import_config_csv_once",
          "config_import/import_once.rs:82 ← start_monitoring.rs:275 · apply.rs:65"
        ),
        table(
          "migration-scope-settings-target-store",
          "Where an imported setting lands",
          "bot_configuration",
          "botcore/src/shared/models/core.rs:242"
        ),
        route(
          "migration-scope-settings-target-record",
          "Bot name and description, written by the bot editor",
          "PUT",
          "/api/bots/config",
          "routes/bot_tree/handle_bot_config_get.rs:428 → :181"
        ),
        route(
          "migration-scope-settings-target-export",
          "Organization export with user, bot and setting counts",
          "GET",
          "/api/organizations/current/export",
          "routes/api_setup.rs:414 → org_handlers/handle_get_organization.rs:202"
        )
      ],
      gaps: [
        gap(
          "migration-scope-settings-gap-import",
          "There is no organization import route; settings are applied through the bot configuration and the config.csv importer",
          "grep 'organizations/current' finds the export route only"
        )
      ],
      warnings: [
        {
          key: "migration-scope-settings-warn-secrets",
          text: "Credential rows are refused by the importer and never copied: the report lists the names an admin must re-enter."
        },
        {
          key: "migration-scope-settings-warn-once",
          text: "The config.csv import runs once per bot; a later scan never reads the file again."
        }
      ],
      verify: {
        key: "migration-scope-settings-verify",
        text: "Open the bot configuration and confirm the LLM slot resolves after its key was re-entered."
      }
    }
  ];

  function byId(id) {
    for (var index = 0; index < LIST.length; index += 1) {
      if (LIST[index].id === id) return LIST[index];
    }
    return null;
  }

  M.scopes = M.scopes || {};
  M.scopes.LIST = LIST;
  M.scopes.byId = byId;
})(window.GBMigration);
