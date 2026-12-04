# Input Guardrails: SSRF, DLP, Injection, Files 🟡 BETA

This page records what happens to untrusted input on its way through the
server: which guard runs, on which path, and what it does *not* cover. The
distinction still matters — a module with no caller protects nothing — but most
of the guards described here are wired today.

Authority: `botserver/crates/botsecurity-core/src/` (`validation/`, `dlp/`,
`prompt_security/`, `upload_policy.rs`, `upload_hostile/`, `file_validation.rs`),
`botserver/crates/botsecurity-crypto/src/cert_pinning/`, the boot file
`botserver/src/main_module/server/run_axum_server_malware_scanner.rs`, and the
call sites named in each section.

## Table of Contents

- [Where each guard runs](#where-each-guard-runs)
- [SSRF](#ssrf)
  - [The wired guard](#the-wired-guard)
  - [The unused regex validator](#the-unused-regex-validator)
- [DLP](#dlp)
  - [E-mail addresses: tokens, not a mask (#3182)](#e-mail-addresses-tokens-not-a-mask-3182)
- [Prompt injection](#prompt-injection)
- [File uploads](#file-uploads)
- [Malware scanning](#malware-scanning)
- [Certificate pinning](#certificate-pinning)
- [Practical reading](#practical-reading)

## Where each guard runs

| Guard | Entry point | Wired? | Call sites |
|---|---|---|---|
| SSRF policy for caller URLs | `validation::validate_url_ssrf_strict`, `validation::fetch_user_url` | **Yes** | `botbasic_data` `GET`/HTTP keyword, Twilio SMS send, webhook delivery, model-account URLs, Vibe browser and domains tool |
| SSRF policy for bucket paths | `execute_get_from::is_safe_path` | **Yes** | `GET FROM` and the relative-path HTTP keywords |
| DLP scan and redaction | `dlp::redact_text` | **Yes** | chat turn (inbound), every bot frame (outbound), Drive/Docs exports |
| Prompt-injection detection | `prompt_security::scan_inbound` / `scan_outbound` | **Yes** | chat turn (inbound), every bot frame (outbound) |
| Upload policy (size, name, extension, MIME, magic bytes, archives) | `upload_policy::validate_upload` | **Yes** | Drive binary/transfer/external upload, Office and project imports, chat attachments, KB ingestion |
| Malware scan | `upload_hostile` + ClamAV adapter | **Yes** | installed once at boot; the upload gate refuses when the verdict is not clean |
| SQL identifier and value sanitising | `sql_guard` (re-exported by `botcore::shared`) | **Yes** | `botbasic_data`, `botdatabase` handlers |
| Command execution allowlist | `command_guard::SafeCommand` | **Yes** | `manager_ops`, console status panel |
| Path and filename sanitising | `path_guard/` | **Yes** | editor, code sandbox, app server, whiteboard export, Vibe site proxy |
| Error sanitising | `error_sanitizer/` | **Yes** | HTTP handlers such as `bottelegram`, `botdrive`, `botintegrations` |
| Security headers and CSRF | `security/headers`, `server/run_axum_server.rs` | **Yes** | global middleware layers |
| Certificate pinning | `cert_pinning::tls_verifier` via `botllm::pinned_http` | **Yes** | every outbound LLM client |
| Regex URL validator | `validation::validate_url_ssrf` | **No** | superseded by `validate_url_ssrf_strict` (#2131); no caller outside the crate |
| Legacy client factory | `CertPinningManager::create_pinned_client*` | **No** | still compiles, no caller; `pinned_builder()` replaced it (#2626) |

## SSRF

### The wired guard

`is_safe_path` (`botbasic_data/src/keywords/get/execute_get_from.rs:52-95`) is
the lexical gate for the `GET` family. It first rejects empty paths, NUL and
control characters, backslashes and encoded traversal (`%2e`, `%2f`, `%5c`,
`%252e`, #2619), then branches:

- an `http://` or `https://` path goes to `validate_url_ssrf_strict` and nothing
  else (`:62-66`);
- anything else must be a relative bucket key: no `..`, no leading `/`, no
  Windows drive letter, no `//`, `~`, `*` or `?`, and every component must be a
  `Component::Normal` (`:67-93`).

`validate_url_ssrf_strict` (`validation/ssrf_guard.rs:226-299`) enforces the
policy itself:

| Rule | Rejects |
|---|---|
| Length and characters | > 2048 bytes, whitespace or control characters |
| Scheme | anything but `http` / `https` |
| Userinfo | `user:password@host` |
| Blocked hosts | a fixed host list and suffix list (localhost, `*.internal`, metadata names, …) |
| IP literals | multicast, documentation, NAT64, loopback, link-local, RFC 1918 and other non-global ranges (`is_blocked_address`, `:180-195`) |
| Obfuscated IPv4 | numeric and `0x`-prefixed spellings that `Url` would normalise (`looks_like_obfuscated_ipv4`, `:211-222`) |

The fetch that actually leaves the process is `fetch_user_url`
(`validation/ssrf_fetch.rs`). It closes the gaps a string check cannot:
it resolves the host and requires **every** answer to be global, disables
automatic redirects and re-validates each hop, re-checks the connected peer
address after the handshake (DNS rebinding), and reads the body under a byte cap
and a total timeout. An allowlisted internal hostname that resolves to a
non-global address is refused exactly like a caller-supplied one (#2618).

Call sites of the strict guard: `botbasic_data/src/keywords/get/mod.rs`,
`botsettings/src/webhook_delivery.rs:53,271`,
`botsettings/src/model_config/accounts.rs:260`,
`botbasic_comms/src/keywords/sms/send_via_twilio.rs:7`,
`botvibe/src/browser.rs:20` and `botvibe/src/domains_tool.rs:56`.

### The unused regex validator

`validate_url_ssrf` (`validation/validate_url_ssrf.rs:43`) runs `validate_url`
first, whose regex requires a dotted hostname with no port and no brackets.
Verified against that regex:

| Input | Result |
|---|---|
| `https://example.com/a` | accepted |
| `http://127.0.0.1/` | rejected by the host blocklist |
| `http://[::ffff:10.0.0.1]/` | rejected earlier — brackets fail the URL regex |
| `https://example.com:8443/` | rejected earlier — ports fail the URL regex |
| `http://internal.corp/` | accepted (no DNS resolution) |

That combination — rejecting every explicit port, never resolving — is why it
was replaced rather than extended. Only `is_blocked_ip` from that module is
still used, by the strict guard.

## DLP

`dlp::redact_text` (`dlp/shared.rs:31-78`) is a process-wide gate lazily built
from `DlpManager::with_defaults()`, and it runs in both directions:

| Path | Direction | Site |
|---|---|---|
| Chat turn, before the prompt, history or tools see the text | inbound | `core/bot/pipeline/exec/mod.rs:103` via `context::redact_inbound` (`:280-287`), which calls `dlp::redact_text_with_email_tokens` |
| Every bot-authored frame, final answers and streamed chunks | outbound | `core/bot/ws/stream/frames.rs:7-16`, called at `:82,:106,:149` |
| Document export from Drive | outbound | `botdrive/src/document_processing/export_document.rs:34` |
| Docs export | outbound | `botdocs/src/handlers_api/export.rs:212,229` |

Defaults (`dlp/dlp_config.rs:3-15`):

| Field | Default |
|---|---|
| `enabled` | `true` |
| `scan_inbound` / `scan_outbound` | `true` / `true` |
| `block_on_violation` | **`false`** |
| `log_violations` | `true` |
| `redact_sensitive_data` | `true` |
| `max_content_length` | 10 MiB |

With the default policy the gate **redacts** rather than blocks: matches are
replaced in the text, a violation is recorded with a content hash (never the
secret), and a tamper-evident `dlp.redact` decision is written (#2624, #2765).
Only a policy with `block_on_violation: true` replaces the whole text with
`[blocked by DLP policy]`. If the manager cannot be built, the gate returns the
text unchanged and logs — DLP is defence in depth, not the only gate.

### E-mail addresses: tokens, not a mask (#3182)

An e-mail address is the one match a tool has to receive. Masking it as
`[EMAIL REDACTED]` before the prompt meant `mail.send` never got a recipient,
so "send an e-mail to someone@example.com" could not be executed and typing the
address again produced the same mask. The inbound gate therefore replaces each
address with a stable token — `⟦email:1⟧`, `⟦email:2⟧`, … in order of
appearance, one token per distinct address — while every other secret keeps its
`[X REDACTED]` label.

The brackets are mathematical white brackets, not `[[…]]`: the
prompt-injection detector classifies `\[\[.*\]\]` as a recursive injection
(High), and with the default `block_on_injection: true` the turn that carries
the token would be blocked before it reached the model.

| Piece | Where | Lifetime |
|---|---|---|
| Tokenised text (prompt, history, tools) | `dlp::EmailTokenMap::tokenize` via `DlpManager::tokenize_emails` | the stored message keeps the token |
| Token → address map | `core/bot/pipeline/turn_emails.rs` | memory only, one turn: the `TurnEmails` guard installed by `exec/mod.rs` removes it on drop, on every exit path |
| Prompt instruction | `turn_emails::instruction` | appended in `exec/context.rs` only for a turn carrying tokens |
| Resolution | `turn_emails::resolve_json` in `api_call/handle.rs` (command params, before consent), `tool_exec/llm_call.rs` (tool arguments) and `llm/stream.rs` (UI plan steps) | the tool receives the real address |

Rules that keep the design honest:

- no address reaches the provider request — the token does;
- the map is never logged and never written to the database, so a transcript
  keeps `⟦email:1⟧` and replaying it to the provider later stays safe;
- a resolved consent request keeps the address, so an approved retry works after
  the turn's map is gone;
- an unknown token (from an earlier turn) is left untouched rather than guessed,
  and the prompt tells the model a placeholder from an earlier message is no
  longer valid — asking the person to type the address once more re-tokenises it
  in the current turn;
- the delivered answer resolves the token so the person sees the address they
  typed, while the stored transcript keeps the token.

The detector covers 16 types: email, phone, credit card, SSN, IP address, API
key, password, AWS access/secret key, private key, JWT, bank account, passport,
driver's licence, health id and caller-registered custom patterns. Counts are
exposed at `GET /api/admin/dlp/violations` (`main_module/routes/dlp_admin.rs`),
which returns numbers only.

## Prompt injection

`prompt_security::scan_inbound` (`prompt_security/shared.rs:43-65`) runs on the
same inbound text as DLP, after redaction
(`core/bot/pipeline/exec/mod.rs:106`):

- 25 regex patterns grouped by `InjectionType` — instruction override, role
  manipulation, system-prompt leak, delimiter injection, encoding bypass,
  jailbreak, exfiltration and recursive injection;
- the decision is typed (`blocked`, `detected`, `threat_level`) and the
  sanitized text replaces the user text when `sanitize_inputs` is on;
- a blocked turn emits the "blocked by a security policy" frame and writes an
  `InjectionAttempt` audit decision with a payload fingerprint (#2625, #2765),
  then stops processing — no model call;
- `scan_outbound` validates model output and returns filtered content when
  `validate_outputs` is on (`ws/stream/frames.rs:15`).

Defaults (`prompt_security/prompt_security_config.rs:3-16`): enabled,
`block_on_injection: true`, `sanitize_inputs: true`, `validate_outputs: true`,
`jailbreak_detection: true`, `content_filtering: true`. Signals are counted at
`GET /api/admin/prompt-security/signals`.

Regex detection of this kind is weak by construction: paraphrase, translation
and base64 with a different prefix evade it. The module's own header says so,
and the code treats the result as a signal with typed telemetry, not as a
boundary. The raw payload is never logged or stored.

## File uploads

`upload_policy::validate_upload` (`botsecurity-core/src/upload_policy.rs`) is
the single gate every upload handler calls before it persists anything. The
rules, in order (`upload_policy.rs:9-43`):

1. empty payloads are refused;
2. the payload must fit the endpoint class cap (`UploadClass`: Drive, chat
   attachment, knowledge base, document/spreadsheet/presentation/project
   import, evidence, video, image, calendar import);
3. the filename is reduced to its last component, stripped of control
   characters and of everything but alphanumerics, `.`, `-`, `_` and space,
   and refused when it starts with `.` or is too long;
4. the **last** extension must be on the class allowlist (`a.png.html` fails);
5. the declared `Content-Type` must agree with the extension;
6. the magic bytes must agree with the extension, via
   `file_validation::detect_mime_type` — with a password-protected OOXML
   package reported as `ArchiveEncrypted` before the generic mismatch (#2522);
7. zip containers are inspected for bombs — entry count, decompressed size,
   unsafe entry names;
8. zip containers then pass the hostile-file gate: compression ratio caps,
   encrypted, nested and macro-bearing parts, SSRF-checked relationship targets
   and a malware verdict (#2522);
9. every other payload gets the same malware verdict through
   `needs_standalone_malware_scan` (#2598).

Drive calls `validate_upload` in `drive_handlers/upload_binary.rs:59`,
`drive_handlers/transfer.rs:170` and `external/routes_upload.rs:144`, after
`check_declared_length` on the request headers. The Office importers (Docs,
Sheets, Slides) call it with their own `UploadClass` (#2522).

This is a **persisted-upload gate**, not request-body middleware: a body that
never reaches an upload handler is not scanned here. Refusals are answered by
`rejection_json` / `rejection_message`, which translate a stable catalogue code
for the request locale and never echo internal detail.

## Malware scanning

The hostile-file gate fails closed when no scanner is registered. Boot installs
the ClamAV adapter before any route can accept an upload
(`main_module/server/run_axum_server_malware_scanner.rs`):

- with `clamscan` on the machine, `register_default_malware_scanner()` installs
  the one-shot ClamAV adapter, and a failed registration **aborts startup**
  (`run_axum_server.rs:289-292`). There is no environment switch to skip it
  (#2606 removed the rollback);
- the exception is the `gblite` edition on a machine without `clamscan`: it
  starts with no scanner, logs that uploads are accepted unscanned, and the
  other hostile-upload checks still run
  (`run_axum_server_malware_scanner.rs:45-72`);
- the adapter calls the shared `antivirus::byte_scan::scan_bytes` primitive
  through `SafeCommand`; a detection, an engine error or an empty payload is a
  typed refusal, never "clean".

## Certificate pinning

`cert_pinning` supports leaf, intermediate and root pins with a per-host map,
backup pins, a `require_pins` switch and a `report_only` mode. Enforcement
happens during the TLS handshake: `tls_verifier.rs` installs a rustls
`ServerCertVerifier` that runs the webpki chain check and then the pure
`pin_decision` predicate on the leaf's SPKI fingerprint (#2626).

Every outbound LLM client starts from `botllm::pinned_http::pinned_builder()`,
so a wrong pin aborts the connection in strict mode. The manager's
`create_pinned_client` / `create_pinned_client_with_options` still exist and
install the same verifying TLS config, but nothing calls them — they are the
legacy API, not the protection path.

Pinning is **opt-in per deployment**. Point `GB_CERT_PINNING_CONFIG` at a JSON
pin-config file to enable it; `GB_CERT_PINNING_DISABLED=1` forces it off. With
no config file the manager is disabled and outbound TLS uses the system trust
store — the default that keeps local/dev working. `require_pins: true` fails
closed: a host with no pins, or a certificate that matches no pin (including
backup pins), is rejected with a sanitized handshake error. `report_only: true`
logs the violation and accepts instead.

## Practical reading

| Question | Answer today |
|---|---|
| Is outbound HTTP from BASIC filtered against private networks? | Yes — strict URL policy, checked DNS answers, re-validated redirects and a post-connect peer check |
| Is inbound prompt text scanned for injection? | Yes — regex signal that can block the turn; evadable by paraphrase or encoding |
| Is user text scanned for secrets before the model sees it? | Yes — DLP redacts and audits (an e-mail address becomes a `⟦email:N⟧` token the mail tools resolve back); blocking requires `block_on_violation` |
| Is outbound model output scanned for secrets? | Yes — the same DLP gate runs on every bot frame before the text is rendered |
| Are uploaded bytes checked against their extension? | Yes — `validate_upload` on every upload handler; Office imports, Drive and chat attachments alike |
| Is a malware scanner registered on the upload gate? | Yes — ClamAV at boot, startup aborts if registration fails; `gblite` without `clamscan` is the documented exception |
| Is TLS pinned for outbound calls? | Only when `GB_CERT_PINNING_CONFIG` is set; strict mode (`require_pins`) fails closed |
| Are SQL identifiers and shell commands constrained? | Yes, via `sql_guard` and `SafeCommand` |

## Related pages

- [Security Policy](./security-policy-admin.md) — the enforced surface and its gaps.
- [Browser Policy and Budgets](./browser-policy.md) — the browsing control plane.
- [System Limits & Rate Limiting](../10-configuration-deployment/system-limits.md) — request limits.
- [Security Protection Tools](./protection-tools.md) — host-level ClamAV, audit and IDS tooling, separate from the upload scanner.
