# Cloud Home

When you switch workspaces or return to a cached Home page, Cloud refreshes your bot list and plan. Earlier replies cannot replace the new list. Wait for the current tiles before choosing **Open chat**.

A paused bot stays visible on Home with a **Paused** badge. Open chat and Copy link are unavailable until the bot is active again.

Choose **New bot** on the Home page to open the creation dialog. Cloud uses your signed-in organization to find the destination. Owners and administrators can create bots when the plan has room. If you lack permission, ask a workspace owner or administrator. Pending bots count toward the limit. For a partner contract, Cloud uses the bot allowance saved with your offer revision. If the plan is full, compare plans when that option is available or contact your provider. Check the destination workspace, name, template and allowance before submitting. Press **Escape** or choose **Cancel** to return to the tile without creating a bot. When session storage is available, reopening the dialog in the same tab restores the draft for that workspace.

Home shows the setup status while a bot is being prepared or if setup fails.
Open chat becomes available when the bot is ready and active. Only a public
bot offers **Copy link**. If setup fails, read the recovery message before
retrying. A dashboard return link opens Home. Press Enter on **New bot** to
open the dialog without leaving Home.

Members need a workspace branch to list organizations. Only platform
administrators can list every organization. The Standard invitation appears
for a single verified Free workspace and stays hidden on the administrator
overview.

**Compare Standard** shows the terms your provider has published. Opening
the comparison does not start a trial or change your subscription. If Cloud
cannot identify one matching active or trial subscription, it leaves the
plan unchanged. Check the workspace and ask your provider to confirm the
subscription before trying again.

Choose **Stay on Free** to dismiss the invitation and return keyboard focus
to **New bot**. Cloud can remember that
choice in this browser when it can identify your account, organization and
the published offer revision. A different offer or a new revision can appear
again. If Cloud cannot confirm a single monthly price, open **Compare Standard**
to check the terms.

The **Users** meter shows the number of users in the organization and the
plan’s seat limit. A dash means Cloud has no confirmed figure to display.
**Unlimited** means the plan explicitly has no cap for that resource.

## Provider support access

In the provider workspace, Support staff can find a customer, check service
health and retry synchronization with a reason. A sync retry does not repeat
a payment. Commercial totals, invoices, quotes, contact details, documents,
usage and audit history stay hidden. Administrators must choose a different
role for staff who need additional permissions.

## Published offers and AI usage

The Offers page lists published Products revisions. Select **Subscribe** on
the card for the intended seller. The checkout link carries that seller and
revision even when another seller publishes the same offer code. An empty
catalog means there are no published offers. A loading error appears separately.

Use **Tab** to move between subscription buttons. Each button references
its offer name and price so assistive technology can distinguish the choices.
At high zoom the cards stack and long names wrap.

A saved edit stays private until you publish it. If another window publishes
first, reload the offer and review the new price before trying again. An
accepted quote keeps the revision you accepted. On a trial invoice, check
the amount due now separately from the recurring price for all seats.

Open the Model Browser to review AI subscription usage for the current
workspace. Each available subscription shows its allowance, prepaid balance,
reset time and next charge type. Usage and hard caps are separate. A failed
lookup leaves the affected subscription unavailable. Only the subscribed customer's branch can view its balance and key ownership. Sellers see their own usage summary.

## Private Cloud requests

Choose the workspace you want to review before checking requests. In the
**Private Cloud requests** section on Home, press **Check requests** to view requests
for that selected workspace. Each result shows its provider, reference and
status. Checking requests leaves billing, compute resources and checkout
unchanged.

## Follow an offer to your first bot

Open the Cloud Store or the link supplied by your hosting provider. Check the
seller, plan and billing period before continuing. If you have an account,
choose **Sign in** on the signup page. The public provider, offer and plan
stay with the link if you return to signup. Contact the seller if the offer
is unavailable. A link by itself does not confirm a purchase.

After signing in, go to **Dashboard**. If an existing bot is listed, open its
tile. If this is a new workspace, finish verification and wait for setup to
complete before creating another bot. If a list fails to load, retry the list
and check the workspace before submitting a creation request again.

When your session expires, sign in again to return to Cloud. A return link
from **Create bot** reopens the dialog on Dashboard. Confirm the selected
workspace and offer before submitting. Return links keep the public selection
and omit credentials and contact details.

See [Cloud and Login components](../../12-ecosystem-reference/component-reference.md)
for details about the services involved.

## Store calculator

Use Tab to move between choices and Enter to select a profile or package.
The selected button reports its pressed state to assistive technology.
Changing the profile keeps your package selection.

If the Store asks you to create an account, choose **Sign in** to use an
existing account. The dialog opens with focus on **Close**. Press **Escape**
or choose **Close** to return to the calculator without submitting the form.

## Managing sign-in providers

Platform superadmins can open **Authentication → Identity providers** and choose Google or Microsoft. Save the configuration before saving a new client secret. The form never displays a stored secret.

**Test connection** applies to the selected provider. If you switch providers while a test is running, run a new test for the selected provider. **Reload** reads the saved configuration again. If access is denied, Cloud hides the editor and clears the unsaved secret.

## Managing SaaS providers

Platform superadmins can open **Provider operations → SaaS Providers**. Search for an existing operating organization and choose its commercial branch; the public name and slug identify the seller in the Store. Other members do not see the navigation entry or provider data.

**Save draft** creates or edits a provider safely without enabling sales. Verify a custom domain before using it for links, and publish an offer with valid settlement configuration before paid sales. A listed provider may use a platform URL without a custom domain.

Preview the impact before pausing or retiring a provider. Pausing stops new sales while preserving existing access, support, invoices and contracted renewals. Retirement requires a customer disposition. Changing the operating organization uses the separate transfer action with its own reason; it is not an ordinary edit. If another administrator changed the provider first, reload before saving to keep the newer revision. Organizations and branches referenced by a provider cannot be removed.

## Navigate Cloud on a phone

Open **Menu** to move focus into navigation. Tab moves through the links
and wraps at the end. Shift+Tab moves in reverse. Press Escape to close
navigation and return to **Menu**. If you use Back or Forward to move
within the same page while the menu is open, Cloud closes it and returns
focus to **Menu**.

Use the language picker in the top bar to choose a language by its native
name. The **Invoices** table and its column headings follow that choice.
On **Authentication**, use the arrow keys to switch between **System**,
**Light** and **Dark**. Choose **System** to follow your device settings.

In **Invoices**, use All, Paid, Open or Overdue to filter the latest 50 records for your signed-in branch. If loading fails, choose **Retry**. Summary cards are hidden for incomplete lists and mixed currencies. The paid total uses the UTC month of the recorded payment date.

On Machines, 3D Printing and Invoices, scroll inside the table to see the
remaining columns. With a keyboard, focus the table region and use the
arrow keys. On Plans, the billing period switch appears when a yearly
offer is available.
