# Unit test coverage by crate

Deterministic inventory of the Rust workspace derived from the root `Cargo.toml` `[workspace].members` table: one row per declared member, each member path assigned once (including renamed packages and nested members), and the `#[test]` / `#[tokio::test]` attributes found under that member's own source tree. It is generated from the tree — never edited by hand:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- unit_coverage_report
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- unit_coverage_report --check
```

The attribute count is a static function count, not a line-coverage percentage, and not proof that a test is compiled, registered, selected or executed. The generator can prove the declared member count, the files scanned, the static attribute count and the reviewed selection dispositions below; per-crate line/branch floors are measured separately by the `unit-coverage` matrix (#2074), and current-run fixture counts live in separate CI `verify-run` JSON artifacts.

## Summary

- Workspace members (Cargo.toml): **143**
- `.rs` files scanned: **7974**
- Test attributes (`#[test]` / `#[tokio::test]`): **16487**
- Members with source test attributes: **138**
- Members with no source test attributes: **5**
- Members with 1–4 test attributes: **20**
- CI full-library selections: **35**
- CI full-binary selections: **0**
- CI platform-specific / integration-only / filtered selections: **1 / 2 / 4**
- Deferred members with explicit disposition: **101**
- Excluded standalone/vendored manifests (outside the denominator): **8**
- Configured coverage floors (separate measured gate): **7**

Run one crate at a time (`cargo test -p <crate> --lib`); the workspace graph does not fit the 4.5 GiB dev container in one go (AGENTS.md).

## Workspace member inventory

| Package | Member path | Targets | Test attributes | Test modules |
|---------|-------------|---------|----------------:|--------------|
| `botserver` | `botserver` | lib; bin: botserver, botserver-tools; feature-gated test files: 40 | 1849 | `activity`, `agent_log`, `apply`, `attached`, +71 more |
| `botsheet` | `botserver/crates/botsheet` | lib; feature-gated test files: 2 | 664 | `aggregate`, `ai`, `cascade`, `cash_flow`, +74 more |
| `botsecurity-core` | `botserver/crates/botsecurity-core` | lib | 656 | `adversarial`, `artifact_classification`, `artifact_classification_ooxml`, `byte_scan_cancel`, +17 more |
| `botslides` | `botserver/crates/botslides` | lib; integration: pptx_preservation, pptx_slide_order, pptx_slide_order_identity, pptx_structural | 633 | `ai`, `alignment`, `create`, `deckgen`, +66 more |
| `botdocs` | `botserver/crates/botdocs` | lib | 596 | `approval`, `ast`, `audit (integration)`, `auth`, +69 more |
| `botvibe` | `botserver/crates/botvibe` | lib; integration: domains_caa, git_engine_flow, knowledge_graph, members_api, tool_executor, tool_schemas | 520 | `budget`, `contract`, `contract_git`, `contract_handler`, +27 more |
| `botanalytics` | `botserver/crates/botanalytics` | lib | 471 | `activity`, `alerts`, `alignment_tree`, `analytics_types`, +42 more |
| `bottest` | `bottest` | lib; bin: bottest; integration: catalog_commands, e2e, email_integration_test, fuzz_regressions, integration, media_filing, media_filing_test, office_fidelity, office_q04_adapter_test, office_stress_test, slo_budget_test, unit | 460 | `accessibility (integration)`, `anonymous_allowlist (integration)`, `api (integration)`, `auth_flow (integration)`, +69 more |
| `botcloud` | `botserver/crates/botcloud` | lib; feature-gated test files: 1 | 435 | `api`, `checkout_order_binding`, `commercial_rules`, `commercial_scope`, +19 more |
| `botcore` | `botserver/crates/botcore` | lib; feature-gated test files: 4 | 431 | `containment`, `from_vault`, `gate`, `index`, +8 more |
| `botsecurity-auth` | `botserver/crates/botsecurity-auth` | lib; feature-gated test files: 2 | 404 | `access_policy`, `admin_shaped_routes`, `app_routes_agent_mode`, `app_routes_approvals`, +22 more |
| `botapp` | `botapp` | lib; bin: botapp; integration: desktop_ipc_security, ipc_scope_tests; feature-gated test files: 2 | 399 | `desktop_ipc_security (integration)`, `ipc_scope`, `payload_cli`, `provision`, +1 more |
| `botdrive` | `botserver/crates/botdrive` | lib; feature-gated test files: 2 | 389 | `apply`, `bucket_scope`, `classify`, `columns`, +29 more |
| `botsettings` | `botserver/crates/botsettings` | lib | 386 | `agent_mode`, `agent_models`, `audit_contract`, `audit_log_redaction`, +22 more |
| `botcompliance` | `botserver/crates/botcompliance` | lib | 354 | `access_review`, `audit`, `audit_boundary`, `audit_logs`, +21 more |
| `botsheet-core` | `botserver/crates/botsheet-core` | lib | 339 | `arrays`, `chart_data`, `chart_report`, `collab_log`, +16 more |
| `botcorepkg` | `botserver/crates/botcorepkg` | lib | 312 | `desktop_hardening`, `dns_config`, `edge_ha`, `edge_ha_apply`, +16 more |
| `botllm` | `botserver/crates/botllm` | lib | 296 | `extract_base_url`, `from_config`, `gate`, `gate_soak`, +14 more |
| `botemail` | `botserver/crates/botemail` | lib; feature-gated test files: 3 | 276 | `auto_responder`, `conversation`, `conversation_render`, `drain`, +7 more |
| `botagent` | `botserver/crates/botagent` | lib | 267 | `agent`, `bridge`, `bridge_live`, `error`, +11 more |
| `botbasic_core` | `botserver/crates/botbasic_core` | lib | 257 | `drive_path`, `resolve_from_scope_row` |
| `botlib` | `botlib` | lib; feature-gated test files: 4 | 241 | `api`, `attachment`, `bundle_plural`, `catalog_note`, +5 more |
| `botbilling` | `botserver/crates/botbilling` | lib | 238 | `commercial`, `format`, `lib`, `metric`, +5 more |
| `botproject` | `botserver/crates/botproject` | lib; integration: mpp_reader_integration | 224 | `calendar_distinct`, `calendar_preservation`, `durability_concurrency`, `durability_failure`, +46 more |
| `botbasic_compiler` | `botserver/crates/botbasic_compiler` | lib; integration: manifest_annotations | 199 | `blocks`, `convert_if_then`, `convert_multiword`, `convert_while_wend_select`, +6 more |
| `botxrm` | `botserver/crates/botxrm` | lib | 178 | `contacts_csv`, `csv_parse`, `forecast`, `integrity`, +2 more |
| `botmarketing` | `botserver/crates/botmarketing` | lib | 172 | `analytics`, `body`, `click_sign`, `direct_send_gate`, +3 more |
| `botsecurity-crypto` | `botserver/crates/botsecurity-crypto` | lib | 172 | `ca`, `config_key_registry`, `config_key_registry_rules`, `encryption`, +6 more |
| `botintegrations` | `botserver/crates/botintegrations` | lib; integration: vault_path | 167 | `auth`, `callback`, `payload`, `plaid`, +2 more |
| `botautotask` | `botserver/crates/botautotask` | lib | 143 | `compile_prompt`, `extract_json_object`, `log_level`, `manifest`, +4 more |
| `botevents` | `botserver/crates/botevents` | lib | 142 | `agui`, `dispatcher`, `envelope`, `events`, +8 more |
| `botmeet` | `botserver/crates/botmeet` | lib | 138 | `secret_resolution` |
| `botbasic_data` | `botserver/crates/botbasic_data` | lib; integration: table_definition_tests; feature-gated test files: 2 | 131 | `csv`, `filter`, `find`, `find_limit`, +4 more |
| `botooxml` | `botserver/crates/botooxml` | lib | 131 | `bridge`, `compare`, `compare_fixture`, `compare_office`, +17 more |
| `botcoredirectory` | `botserver/crates/botcoredirectory` | lib | 124 | `logout` |
| `botbasic_comms` | `botserver/crates/botbasic_comms` | lib; feature-gated test files: 4 | 114 | `delegate_to_bot`, `options`, `recurrence`, `sms_priority`, +4 more |
| `botsources` | `botserver/crates/botsources` | lib; integration: bundled_skills, connector_guard, mcp_discovery, mcp_discovery_recovery; feature-gated test files: 2 | 109 | `bundled_skills (integration)`, `connector_guard (integration)`, `integrations_handlers`, `mcp_discovery (integration)`, +2 more |
| `botvideo` | `botserver/crates/botvideo` | lib | 105 | `analytics`, `chat_ai`, `effects`, `image_to_video`, +4 more |
| `botbasic_ai` | `botserver/crates/botbasic_ai` | lib | 101 | `from_config`, `http_signature`, `multimodal`, `outbound`, +1 more |
| `botdomains` | `botserver/crates/botdomains` | lib | 95 | `cloudflare`, `desec`, `dynadot`, `namecheap`, +1 more |
| `botsecurity-protection` | `botserver/crates/botsecurity-protection` | lib | 95 | inline `#[cfg(test)]` modules |
| `botbanking` | `botserver/crates/botbanking` | lib | 92 | `cashflow_rules`, `dashboard`, `handlers`, `intent`, +4 more |
| `botui` | `botui` | lib; bin: botui; feature-gated test files: 4 | 90 | `security_headers` |
| `botcalendar` | `botserver/crates/botcalendar` | lib | 87 | `convert`, `free_slots`, `imip`, `imip_reply`, +1 more |
| `botbasic_system` | `botserver/crates/botbasic_system` | lib; feature-gated test files: 2 | 83 | `coerce_value`, `cosine_similarity`, `create_task`, `error_type`, +5 more |
| `botmonitoring` | `botserver/crates/botmonitoring` | lib | 83 | `collector`, `policy`, `serializers`, `tile_drilldown` |
| `botcoreoauth` | `botserver/crates/botcoreoauth` | lib | 82 | `cookies`, `oauth_identity`, `pkce`, `providers`, +2 more |
| `botchannels` | `botserver/crates/botchannels` | lib | 81 | `channel_type`, `handoff`, `result`, `send_payload`, +2 more |
| `botwhatsapp` | `botserver/crates/botwhatsapp` | lib | 80 | `utils`, `webhooks` |
| `botconsent` | `botserver/crates/botconsent` | lib | 78 | `review (integration)`, `revision (integration)`, `security (integration)`, `store`, +1 more |
| `botmemory` | `botserver/crates/botmemory` | lib | 71 | `api`, `extract`, `import`, `models`, +4 more |
| `botcoresecrets` | `botserver/crates/botcoresecrets` | lib; integration: first_boot | 70 | `first_boot (integration)`, `registry`, `resolve`, `vault_status_https` |
| `botweba` | `botserver/crates/botweba` | lib | 70 | `base_url (integration)`, `bot_management_page (integration)`, `bot_name (integration)`, `click (integration)`, +8 more |
| `botworkspaces` | `botserver/crates/botworkspaces` | lib | 70 | `block_ops`, `domain`, `page_move`, `page_ops`, +2 more |
| `botscale` | `botserver/crates/botscale` | lib; integration: acceptance, architecture, capacity_qualification, hyperscale_cells, rolling_upgrade | 68 | `acceptance (integration)`, `architecture (integration)`, `capacity_qualification (integration)`, `hyperscale_cells (integration)`, +1 more |
| `botconnectors` | `botserver/crates/botconnectors` | lib | 66 | `api`, `api_scope`, `knowledge`, `supplier_boundary` |
| `botbrowserpolicy` | `botserver/crates/botbrowserpolicy` | lib | 64 | `api`, `budget_adversarial`, `jwt`, `policy_adversarial` |
| `botautomation` | `botserver/crates/botautomation` | lib; integration: delayed_work_queue | 62 | `api_helpers`, `delayed_work_queue (integration)`, `mod (integration)` |
| `botpeople` | `botserver/crates/botpeople` | lib | 62 | `directory`, `export`, `scope`, `time_clock_schedule` |
| `botproviders` | `botserver/crates/botproviders` | lib; feature-gated test files: 2 | 62 | `digitalocean`, `hetzner`, `oracle`, `ovh`, +1 more |
| `bottelegram` | `botserver/crates/bottelegram` | lib | 59 | `payload`, `types`, `webhook`, `webhook_gate` |
| `botattendance` | `botserver/crates/botattendance` | lib; feature-gated test files: 1 | 56 | `list_queue`, `llm_assist_config`, `llm_assist_write`, `prompt`, +1 more |
| `botlearn` | `botserver/crates/botlearn` | lib | 54 | `certification`, `content_store`, `gamification`, `routes_learn`, +1 more |
| `botsampledata` | `botserver/crates/botsampledata` | lib | 54 | `data`, `drive`, `programs`, `sample` |
| `botvision` | `botserver/crates/botvision` | lib | 53 | `blocks (integration)`, `engine (integration)`, `mod (integration)`, `sources (integration)` |
| `botretail` | `botserver/crates/botretail` | lib | 49 | `catalog`, `pos`, `pricing`, `promotion`, +1 more |
| `botcanvas` | `botserver/crates/botcanvas` | lib | 47 | `auth`, `convert`, `export`, `models`, +2 more |
| `boteval` | `botserver/crates/boteval` | lib; bin: boteval-run; feature-gated test files: 1 | 45 | inline `#[cfg(test)]` modules |
| `bottasks` | `botserver/crates/bottasks` | lib | 45 | `deadline_delivery`, `deadline_reply_timeline`, `redistribution` |
| `botdatabase` | `botserver/crates/botdatabase` | lib | 44 | inline `#[cfg(test)]` modules |
| `botinstagram` | `botserver/crates/botinstagram` | lib | 41 | `adapter`, `auth`, `campaign`, `types` |
| `botkyc` | `botserver/crates/botkyc` | lib | 41 | `commit`, `compliance`, `handlers`, `intent`, +2 more |
| `botmsteams` | `botserver/crates/botmsteams` | lib | 41 | `adapter`, `fixtures`, `jwt`, `types` |
| `botdashboards` | `botserver/crates/botdashboards` | lib | 39 | `dashboard`, `data_sources`, `storage` |
| `botdeployment` | `botserver/crates/botdeployment` | lib | 39 | `gateway_auth_acceptance` |
| `botplan` | `botserver/crates/botplan` | lib | 39 | `auth`, `collaboration`, `default_status`, `handler`, +1 more |
| `botdesigner` | `botserver/crates/botdesigner` | lib | 37 | `adapter`, `handlers` |
| `botbrazil` | `botserver/crates/botbrazil` | lib | 36 | inline `#[cfg(test)]` modules |
| `botdesktop` | `botserver/crates/botdesktop` | lib | 36 | inline `#[cfg(test)]` modules |
| `botproducts` | `botserver/crates/botproducts` | lib | 36 | `cloud_offers`, `pricing`, `write_scope` |
| `botschema` | `botschema` | lib; feature-gated test files: 2 | 36 | `goals_archive`, `schema_invariants`, `struct_contract` |
| `botresearch` | `botserver/crates/botresearch` | lib | 35 | `bot_scope_clause`, `handle_export_citations` |
| `botfraud` | `botserver/crates/botfraud` | lib | 34 | `actions`, `rules_condition`, `scoring_aggregate`, `types` |
| `bottickets` | `botserver/crates/bottickets` | lib | 34 | `get_bot_context`, `handle_ai_suggest`, `html_escape`, `list_categories`, +4 more |
| `botbrowser` | `botserver/crates/botbrowser` | lib | 31 | inline `#[cfg(test)]` modules |
| `botcontracts` | `botserver/crates/botcontracts` | lib | 29 | inline `#[cfg(test)]` modules |
| `botattendant` | `botserver/crates/botattendant` | lib | 28 | `attachments`, `lifecycle` |
| `botmarketplace` | `botserver/crates/botmarketplace` | lib | 27 | inline `#[cfg(test)]` modules |
| `botpaper` | `botserver/crates/botpaper` | lib | 26 | `owner_isolation`, `utils` |
| `botpos` | `botserver/crates/botpos` | lib | 26 | `handlers`, `parse_decimal` |
| `botapi` | `botserver/crates/botapi` | lib | 25 | `system` |
| `botgit` | `botserver/crates/botgit` | lib | 25 | `issue_4503`, `issue_4504`, `resolve_repo` |
| `botqdrant` | `botserver/crates/botqdrant` | lib | 25 | `from_url_secret` |
| `botsocial` | `botserver/crates/botsocial` | lib | 25 | `analytics`, `comment`, `handle_add_comment`, `handle_trending_topics` |
| `botlegal` | `botserver/crates/botlegal` | lib | 24 | `cookie_info`, `scope` |
| `botsales` | `botserver/crates/botsales` | lib | 22 | inline `#[cfg(test)]` modules |
| `bottimeseries` | `botserver/crates/bottimeseries` | lib | 22 | `config`, `line_protocol`, `message` |
| `botbasic_types` | `botserver/crates/botbasic_types` | lib | 21 | `runtime`, `types_contract` |
| `botcorebot` | `botserver/crates/botcorebot` | lib | 17 | `error`, `trigger_kind`, `utils` |
| `bothr` | `botserver/crates/bothr` | lib | 17 | inline `#[cfg(test)]` modules |
| `botsecurity` | `botserver/crates/botsecurity` | lib | 17 | inline `#[cfg(test)]` modules |
| `botclock` | `botserver/crates/botclock` | lib | 16 | inline `#[cfg(test)]` modules |
| `botcoresession` | `botserver/crates/botcoresession` | lib; feature-gated test files: 1 | 14 | `concurrency`, `page_window`, `run_session_task` |
| `botinventory` | `botserver/crates/botinventory` | lib | 14 | `intent` |
| `botm365` | `botserver/crates/botm365` | lib | 14 | inline `#[cfg(test)]` modules |
| `botplayer` | `botserver/crates/botplayer` | lib | 14 | `media`, `validation` |
| `botuifragments` | `botserver/crates/botuifragments` | lib | 14 | `shells` |
| `botminutes` | `botserver/crates/botminutes` | lib | 12 | `forms`, `parse_dt` |
| `bottax` | `botserver/crates/bottax` | lib | 12 | inline `#[cfg(test)]` modules |
| `bottimeclock` | `botserver/crates/bottimeclock` | lib | 10 | inline `#[cfg(test)]` modules |
| `botbiometry` | `botserver/crates/botbiometry` | lib | 9 | inline `#[cfg(test)]` modules |
| `botmaintenance` | `botserver/crates/botmaintenance` | lib | 9 | inline `#[cfg(test)]` modules |
| `botmodelsbridge` | `botserver/crates/botmodelsbridge` | lib | 9 | inline `#[cfg(test)]` modules |
| `botscale-pg` | `botserver/crates/botscale-pg` | lib | 9 | inline `#[cfg(test)]` modules |
| `botgl` | `botserver/crates/botgl` | lib | 8 | `reports` |
| `botmultimodal` | `botserver/crates/botmultimodal` | lib | 8 | `from_provider` |
| `botlog` | `botserver/crates/botlog` | lib | 6 | inline `#[cfg(test)]` modules |
| `botsearch` | `botserver/crates/botsearch` | lib | 5 | inline `#[cfg(test)]` modules |
| `botcontracts-events` | `botserver/crates/botcontracts-events` | lib | 4 | inline `#[cfg(test)]` modules |
| `boteditor` | `botserver/crates/boteditor` | lib | 4 | inline `#[cfg(test)]` modules |
| `boterp` | `botserver/crates/boterp` | lib | 3 | inline `#[cfg(test)]` modules |
| `bottemplates` | `botserver/crates/bottemplates` | lib | 3 | inline `#[cfg(test)]` modules |
| `botchannelbindings` | `botserver/crates/botchannelbindings` | lib | 2 | inline `#[cfg(test)]` modules |
| `botcontracts-auth` | `botserver/crates/botcontracts-auth` | lib | 2 | inline `#[cfg(test)]` modules |
| `botrealtime-role` | `botserver/crates/botrealtime-role` | bin: botrealtime, botrealtime-role; integration: process | 2 | `process (integration)` |
| `botagents` | `botserver/crates/botagents` | bin: botagents; integration: process | 1 | `process (integration)` |
| `botchannels-core` | `botserver/crates/botchannels-core` | lib | 1 | inline `#[cfg(test)]` modules |
| `botcontracts-ai` | `botserver/crates/botcontracts-ai` | lib | 1 | inline `#[cfg(test)]` modules |
| `botcontracts-storage` | `botserver/crates/botcontracts-storage` | lib | 1 | inline `#[cfg(test)]` modules |
| `botgateway` | `botserver/crates/botgateway` | bin: botgateway; integration: process | 1 | `process (integration)` |
| `botinference` | `botserver/crates/botinference` | bin: botinference; integration: process | 1 | `process (integration)` |
| `botintegrationworker` | `botserver/crates/botintegrationworker` | bin: botintegrationworker; integration: process | 1 | `process (integration)` |
| `botmail` | `botserver/crates/botmail` | bin: botmail; integration: process | 1 | `process (integration)` |
| `botoffice` | `botserver/crates/botoffice` | bin: botoffice; integration: process | 1 | `process (integration)` |
| `botroleengines` | `botserver/crates/botroleengines` | lib; integration: role_features | 1 | `role_features (integration)` |
| `botscheduler` | `botserver/crates/botscheduler` | bin: botscheduler; integration: process | 1 | `process (integration)` |
| `botvibe-control` | `botserver/crates/botvibe-control` | bin: botvibe-control; integration: process | 1 | `process (integration)` |
| `botvibe-host` | `botserver/crates/botvibe-host` | bin: botvibe-host; integration: process | 1 | `process (integration)` |
| `bothandoff` | `botserver/crates/bothandoff` | lib | 0 | — |
| `botitsm` | `botserver/crates/botitsm` | lib | 0 | — |
| `botnvidia` | `botserver/crates/botnvidia` | lib | 0 | — |
| `botpublic` | `botserver/crates/botpublic` | lib | 0 | — |
| `botzip` | `botserver/crates/botzip` | lib | 0 | — |

## Members without source test attributes

Every member below has zero static test attributes. The reason states whether it is thin glue (Tier C: covered by the integration suite and listed in `coverage-exclusions.toml`) or a **gap** — a crate that does hold pure logic and still needs a test.

| Package | Reason |
|---------|--------|
| `bothandoff` | Thin CRUD: handlers/db/routes/storage over the `handoff_*` tables. |
| `botitsm` | Thin CRUD: handlers/db/routes/storage over the `itsm_*` tables. |
| `botnvidia` | Shells out to `nvidia-smi`; no pure logic. |
| `botpublic` | Twelve lines of route registration. |
| `botzip` | **Unclassified** — needs a tier decision. |

## Members with fewer than five test attributes

| Package | Tests | Test modules |
|---------|------:|--------------|
| `botcontracts-events` | 4 | inline `#[cfg(test)]` modules |
| `boteditor` | 4 | inline `#[cfg(test)]` modules |
| `boterp` | 3 | inline `#[cfg(test)]` modules |
| `bottemplates` | 3 | inline `#[cfg(test)]` modules |
| `botchannelbindings` | 2 | inline `#[cfg(test)]` modules |
| `botcontracts-auth` | 2 | inline `#[cfg(test)]` modules |
| `botrealtime-role` | 2 | `process (integration)` |
| `botagents` | 1 | `process (integration)` |
| `botchannels-core` | 1 | inline `#[cfg(test)]` modules |
| `botcontracts-ai` | 1 | inline `#[cfg(test)]` modules |
| `botcontracts-storage` | 1 | inline `#[cfg(test)]` modules |
| `botgateway` | 1 | `process (integration)` |
| `botinference` | 1 | `process (integration)` |
| `botintegrationworker` | 1 | `process (integration)` |
| `botmail` | 1 | `process (integration)` |
| `botoffice` | 1 | `process (integration)` |
| `botroleengines` | 1 | `role_features (integration)` |
| `botscheduler` | 1 | `process (integration)` |
| `botvibe-control` | 1 | `process (integration)` |
| `botvibe-host` | 1 | `process (integration)` |

## CI test selection and dispositions

Generated from `workspace-test-matrix.toml` and the workflow selectors in the tree. Source presence here is not execution evidence: per-fixture run reports (`verify-run` JSON artifacts) carry package, target, feature set, selector, executed, skipped and failed counts for a tested revision.

| Category | Members |
|----------|--------:|
| Full library (`--lib`, unfiltered) | 35 |
| Full binary (`--bin`, unfiltered) | 0 |
| Platform-specific | 1 |
| Integration-only | 2 |
| Filtered / feature-specific | 4 |
| Deferred (reviewed disposition) | 101 |

### Selected members

| Package | Category | Job(s) | Selector(s) |
|---------|----------|--------|-------------|
| `botagent` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botanalytics` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botapi` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botapp` | platform_specific | botapp-security | cargo test -p botapp --test desktop_ipc_security |
| `botbasic_comms` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botbasic_types` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botchannels` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botcore` | filtered | botcore-admission-tests, feature-manifest | cargo test -p botcore --lib --no-default-features --features chat shared::memory_admission::gate::tests:: <br> cargo test -p botcore --no-default-features --features desktop-local,chat,drive manifest_reports_only_requested_features |
| `botdocs` | full_library | bottest-unit, malware-clamav, workspace-tests | cargo test --locked -p botdocs --lib docx_patch::story_tests <br> cargo test --locked -p botdocs --lib handlers_api::docx_story::release_gate_tests <br> cargo test --locked -p botdocs --lib handlers_api::docx_story::roundtrip_tests <br> cargo test --locked -p botdocs --lib handlers_api::docx_story::router_tests <br> cargo test --locked -p botdocs --lib handlers_api::docx_story_map::multi_story_router_tests <br> cargo test --locked -p botdocs --lib office_bridge::tests <br> cargo test -p ${{ matrix.crate }} --lib <br> cargo test -p botdocs --lib hostile_ <br> cargo test -p botdocs --lib hostile_corpus |
| `botdrive` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botemail` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `boterp` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `boteval` | filtered | evaluate | cargo test -p boteval --features http,vibe |
| `botevents` | filtered | botevents-fixture-tests | cargo test -p botevents --lib office::runtime::runtime_tenant_tests:: |
| `botinstagram` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botintegrations` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botlib` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botlog` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botmsteams` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botooxml` | full_library | botooxml-wasm, workspace-tests | cargo test --locked -p botooxml --lib bridge <br> cargo test -p ${{ matrix.crate }} --lib |
| `botpaper` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botproducts` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botproject` | full_library | workspace-tests | cargo test --color never -p botproject --lib import_xml_fidelity_tests <br> cargo test --color never -p botproject --test mpp_reader_integration <br> cargo test -p ${{ matrix.crate }} --lib |
| `botrealtime-role` | integration_only | unit-tests | cargo test --locked -p botgateway -p botrealtime-role --test process |
| `botsales` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botschema` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botsecurity-auth` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botsecurity-core` | filtered | malware-clamav, office-fidelity | cargo test --locked -p botsecurity-core --lib office_release <br> cargo test -p botsecurity-core --lib -- --ignored clamav_upload_gate_detects_eicar_and_accepts_clean_file --nocapture <br> cargo test -p botsecurity-core --lib antivirus::byte_scan |
| `botserver` | full_library | unit-tests | cargo test -p botserver --bin botserver --lib <br> cargo test -p botserver --lib route_contract |
| `botsettings` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botsheet` | full_library | bottest-unit, malware-clamav, workspace-tests | cargo test -p ${{ matrix.crate }} --lib <br> cargo test -p botsheet --lib hostile_ <br> cargo test -p botsheet --lib hostile_import_tests |
| `botsheet-core` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botslides` | full_library | malware-clamav, workspace-tests | cargo test -p ${{ matrix.crate }} --lib <br> cargo test -p botslides --lib hostile_corpus |
| `botsources` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `bottasks` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `bottelegram` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `bottest` | integration_only | bottest-unit, data-integrity, office-fidelity | cargo test --locked -p bottest --test office_fidelity <br> cargo test --locked -p bottest --test office_fidelity --no-run --message-format=json <br> cargo test --locked -p bottest --test office_fidelity" <br> cargo test --locked -p bottest --test office_q04_adapter_test <br> cargo test -p bottest --features integration --test integration data_integrity -- --nocapture --test-threads=1 <br> cargo test -p bottest --test fuzz_regressions <br> cargo test -p bottest --test slo_budget_test <br> cargo test -p bottest --test unit |
| `botui` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botvibe` | full_library | vm-hours-metering-tests, workspace-tests | cargo test -p ${{ matrix.crate }} --lib <br> cargo test -p botvibe --lib metering -- --nocapture |
| `botvision` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botwhatsapp` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |
| `botxrm` | full_library | workspace-tests | cargo test -p ${{ matrix.crate }} --lib |

### Deferred members (reviewed exceptions)

| Package | Test attributes | Owner | Reason | Follow-up |
|---------|----------------:|-------|--------|-----------|
| `botagents` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botattendance` | 56 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botattendant` | 28 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botautomation` | 62 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botautotask` | 143 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbanking` | 92 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbasic_ai` | 101 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbasic_compiler` | 199 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbasic_core` | 257 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbasic_data` | 131 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbasic_system` | 83 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbilling` | 238 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbiometry` | 9 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbrazil` | 36 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbrowser` | 31 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botbrowserpolicy` | 64 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcalendar` | 87 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcanvas` | 47 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botchannelbindings` | 2 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botchannels-core` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botclock` | 16 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcloud` | 435 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcompliance` | 354 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botconnectors` | 66 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botconsent` | 78 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcontracts` | 29 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcontracts-ai` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcontracts-auth` | 2 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcontracts-events` | 4 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcontracts-storage` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcorebot` | 17 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcoredirectory` | 124 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcoreoauth` | 82 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcorepkg` | 312 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcoresecrets` | 70 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botcoresession` | 14 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botdashboards` | 39 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botdatabase` | 44 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botdeployment` | 39 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botdesigner` | 37 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botdesktop` | 36 | workspace-test maintainers | Desktop inventory/desktop-boundary crate; it needs the dedicated desktop job libraries and must not run in the plain Linux unit job. | #4162 follow-up: decide a dedicated botdesktop job alongside #2497 or keep it deferred |
| `botdomains` | 95 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `boteditor` | 4 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botfraud` | 34 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botgateway` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botgit` | 25 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botgl` | 8 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bothandoff` | 0 | workspace-test maintainers | No source test attributes under the member tree; there is no unit-test selection to claim yet. | #4162 review: add focused tests or record the explicit thin-glue rationale |
| `bothr` | 17 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botinference` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botintegrationworker` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botinventory` | 14 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botitsm` | 0 | workspace-test maintainers | No source test attributes under the member tree; there is no unit-test selection to claim yet. | #4162 review: add focused tests or record the explicit thin-glue rationale |
| `botkyc` | 41 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botlearn` | 54 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botlegal` | 24 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botllm` | 296 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botm365` | 14 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmail` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmaintenance` | 9 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmarketing` | 172 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmarketplace` | 27 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmeet` | 138 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmemory` | 71 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botminutes` | 12 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmodelsbridge` | 9 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmonitoring` | 83 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botmultimodal` | 8 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botnvidia` | 0 | workspace-test maintainers | No source test attributes under the member tree; there is no unit-test selection to claim yet. | #4162 review: add focused tests or record the explicit thin-glue rationale |
| `botoffice` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botpeople` | 62 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botplan` | 39 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botplayer` | 14 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botpos` | 26 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botproviders` | 62 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botpublic` | 0 | workspace-test maintainers | No source test attributes under the member tree; there is no unit-test selection to claim yet. | #4162 review: add focused tests or record the explicit thin-glue rationale |
| `botqdrant` | 25 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botresearch` | 35 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botretail` | 49 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botroleengines` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsampledata` | 54 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botscale` | 68 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botscale-pg` | 9 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botscheduler` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsearch` | 5 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsecurity` | 17 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsecurity-crypto` | 172 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsecurity-protection` | 95 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botsocial` | 25 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bottax` | 12 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bottemplates` | 3 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bottickets` | 34 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bottimeclock` | 10 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `bottimeseries` | 22 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botuifragments` | 14 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botvibe-control` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botvibe-host` | 1 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botvideo` | 105 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botweba` | 70 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botworkspaces` | 70 | workspace-test maintainers | Library has source test attributes but is not in the workspace-tests matrix yet; no full-library selector is claimed. | #4162 follow-up: add to workspace-tests after the per-crate memory budget check |
| `botzip` | 0 | workspace-test maintainers | No source test attributes under the member tree; there is no unit-test selection to claim yet. | #4162 review: add focused tests or record the explicit thin-glue rationale |

### Offline fixtures

| Fixture | Package | Target | Features | Selector | Required tests | Job |
|---------|---------|--------|----------|----------|----------------|-----|
| `admission` | `botcore` | lib | no-default, chat | `shared::memory_admission::gate::tests::` | `over_upload_cap_returns_413`, `small_ceiling_refuses_a_peak_that_a_laptop_admits`, `busy_class_returns_429_then_recovers_on_drop`, `classes_do_not_share_permits`, `snapshot_exposes_cgroup_queue_and_fairness_state`, `queued_waiter_is_observable_and_cancellation_safe`, `async_admission_succeeds_when_a_slot_is_free`, `the_peak_budget_is_shared_across_office_classes`, `a_small_save_is_not_starved_by_large_office_work`, `one_tenant_cannot_hold_every_office_class`, `the_waiting_queue_is_bounded_by_upload_bytes`, `the_waiting_queue_is_bounded_by_count`, `the_snapshot_stays_content_free`, `a_refused_reservation_leaves_no_drift`, `fairness_refusals_are_retryable` | botcore-admission-tests |
| `events` | `botevents` | lib | default | `office::runtime::runtime_tenant_tests::` | `scope_ownership_is_exact_and_fails_closed`, `two_tenants_cannot_list_or_replay_each_others_dead_letters`, `an_invalid_scope_has_no_pipeline_at_all` | botevents-fixture-tests |
| `vm-hours-metering` | `botvibe` | lib | default | `metering` | `accounting_model_settles_once_and_excludes_downtime`, `failed_skipped_and_unaccounted_observations_never_settle`, `record_observation_sql_guards_running_checkpoint_and_account_flag`, `samples_stop_retries_and_restarts_settle_each_interval_once`, `legacy_vm_hour_rows_stay_intact_and_excluded_from_views_and_caps` | vm-hours-metering-tests |

### Excluded standalone and vendored manifests

| Path | Package | Reason |
|------|---------|--------|
| `3rdparty/docx-rs` | `docx-rs` | vendored third-party code |
| `3rdparty/pdf-extract` | `pdf-extract` | vendored third-party code |
| `3rdparty/umya-spreadsheet` | `umya-spreadsheet` | vendored third-party code |
| `botdevice` | `botdevice` | excluded by root Cargo.toml |
| `desktop/windows/incus-wsl/Cargo.toml` | `incus` | standalone workspace |
| `fuzz/Cargo.toml` | `gb-fuzz` | standalone workspace |
| `scripts/botcheck/Cargo.toml` | `botcheck` | standalone workspace |
| `scripts/botcheck/static-server/Cargo.toml` | `dev-static-server` | standalone workspace |

### Coverage floors (separate from test selection)

Configured floors in `coverage-exclusions.toml`: **7** (`botbasic_types`, `botdocs`, `botlib`, `botlog`, `botsheet`, `botslides`, `bottest`). Coverage measurement runs in the separate `unit-coverage` matrix and is not inferred from source test presence or from the selection table above.
