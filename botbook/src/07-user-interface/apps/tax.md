# Tax 🟡 PREVIEW - Fiscal Management

<img src="../../assets/suite/tax-screen.svg" alt="Tax document screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where Tax appears in the General Bots desktop">

## What it is

Tax issues Brazilian tax documents: NF-e, NFS-e and CT-e (registry description for `tax`).

## Open it

The registry lists `tax` as preview-only. Turn on **Preview mode**, click **Start**, type **Tax** and select its tile; see [Find an app](../../desktop/01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Issue an invoice | **Issue NFe**, **Issue** |
| Issue a service note | **Issue NFSe** |
| Issue a transport document | **Transport Documents (CT-e)**, **Issue CT-e** |
| Identify the company | **Company name or CNPJ** |
| Fill an item | **CFOP**, **Products**, **Description**, **Amount (R$)** |
| Fill a transport entry | **Sender**, **Origin City**, **Destination City**, **Weight (kg)**, **Mode** |
| Retrieve the result | **Download**, **Errors** |

1. Choose **Issue NFe**, **Issue NFSe** or **Issue CT-e**.
2. Fill the fields shown for that document, for example **Company name or CNPJ**, **CFOP** and **Products**.
3. Choose **Issue**, then **Download** the result; **Errors** reports a failed issue.

## Limits

- Preview-only: the registry assigns `tax` to `LauncherVisibility::Preview`.
- The three document types declared in the shipped UI are NF-e, NFS-e and CT-e; no fourth type is present in the markup.
- **Service unavailable** is the app's own message when the backing service cannot be reached.

## Related

- [Find an app](../../desktop/01-find-an-app.md)
