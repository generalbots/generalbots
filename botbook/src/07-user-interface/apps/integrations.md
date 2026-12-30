# Integrations

Search **Explore** by provider or action. Open a card to inspect permissions,
authentication fields and available actions. Viewing a profile does not connect
the account.

## Shared credentials

When connecting a provider, choose an existing Vault credential you can
access or enter new values to create one. Connections that share an item
use its current version after rotation. Revoking a connection keeps the
credential available for other connections. Vault refuses to delete an item
while any integration still references it.

## Access and data scope

**API keys & webhooks** lists the signed-in user's keys and endpoints. Copy
each new secret when it appears. Only the key prefix and metadata remain
visible after reload. Registering a webhook requires an HTTPS endpoint and
available Vault storage. If Vault is unavailable, the form reports the storage
failure and leaves the webhook unsaved. Revoking an API key disables it
and retains its metadata in the list. **Send test** queues an external delivery for an
active endpoint. **Webhook deliveries** reads the existing log, including
response codes and retry counts, without sending anything.

**ETL & connectors** lists connectors and jobs for the selected bot and
branch. Test checks the saved connector locally. Sync and Run now record
local previews. A successful preview does not verify provider credentials or
indicate delivery to an external system. For manually created connectors,
a preview records status and time without copying rows. Only the sample
pair below supports a local row copy.

## Sample data

A local debug build with sample data enabled loads these examples at startup
for the dedicated sample organization, branch and bot. Select that workspace
to inspect them. To reload, a sample administrator can choose **Load sample data** or open
`/suite/integrations/integrations.html?fixture=1`. Repeating the load preserves
existing rows. The fixture creates no usable credentials.

The sample REST source and CSV destination are disabled for external work.
Sync the sample source or run **Sample ETL sync** to copy one example row
between those records locally. Inspect the job's last run and run count.
The disabled sample webhook has two example deliveries, with HTTP 200 and
502 responses. Its history remains available without a send action.

The connector pair and job are shared within the sample bot. The revoked
provider records, inactive key metadata, disabled webhook and delivery log
belong to the primary sample user on startup. A manual load uses the signed-in
administrator as the owner. Keys and webhooks are personal
resources and remain visible to their owner when switching bots.
