# Plugins

The Plugin Manager lists installed manifests and lets an administrator search
plugin names and command names. Open a plugin card to review its version,
functions, permissions, signature status and activation state. Activation is a
separate action from installation. A failed request keeps the last confirmed
list visible.

Uploads and activation changes require plugin signing to be configured on the
server. When signing is unavailable, the upload control stays disabled and the
page explains why. The manager validates a selected manifest before showing a
review; canceling the review does not submit an upload. A successful install
is reported only after the returned list confirms the requested plugin and
version.

## Local sample fixtures

The repository includes deterministic inert manifests under
`botserver/crates/botdesigner/fixtures/plugins/`:

- `sample_enabled_4766.json` describes the read-only `sample-crm` command
  `lookup_customer` and starts enabled.
- `sample_disabled_4766.json` describes `sample-notes` and starts disabled.
- `invalid_signature_4766.json` must be rejected by signature verification.
- `seed_plugins_4766.json` records the fixture object keys and expected load
  results.

The fixtures use `api.example.com`, synthetic IDs and a test-only signing key;
they do not contact the host. Seed them only in an isolated disposable local
workspace with `GB_PLUGIN_SIGNING_KEY` configured. As an administrator, issue
an authenticated `POST /api/ui/plugins/sample` request from the local suite
session, then reload the Plugin Manager. The endpoint writes objects missing
from that workspace's `plugins/` directory. It preserves objects already
present, so use a fresh disposable workspace for a clean repeat. Do not use
the fixture key outside tests or demo data.

These manifests are also used by offline seed tests; their presence in the
repository does not mean they are automatically installed in a local UAT
workspace. The sample endpoint returns a signing configuration error when the
local server has no signing key. Browser checks of install, activation and
removal still require a signing-enabled local stack and should use only this
synthetic fixture data.
