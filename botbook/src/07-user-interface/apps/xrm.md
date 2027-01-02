# Historical proposals and contracts

In XRM, open **Historical** and load a Drive inventory as JSON. Each entry
needs a path such as `Clients/Orion/Proposals/2021/quote.pdf`. Use **Preview
import** to check the proposed account and deal before saving. Missing
amounts and dates stay blank and appear in the review list.

**Import now** records the account, deal, attachment reference and timeline
activity in the current branch. Repeating a normalized path in that branch
does not create a second deal. The inventory contains metadata only. Keep
the original file in Drive at its recorded path. Import does not upload,
copy or delete the original.

Mark sensitive entries with a confidentiality value such as `personal`,
`restricted` or `confidential`. XRM skips those paths even when another
entry for the same path has a less restrictive label. Check classifications
before import because the importer cannot inspect the contents of a file.

In **Historical proposals & contracts** in XRM, Workspace or Research,
enter the customer name or a few words from a proposal and choose **Search
archive**. Results show the saved summary, Drive path and XRM deal ID.
This local lookup does not send inventory data to web search or an AI model.

## Customer activity across sellers

Open the customer account in the selling branch to review its commercial
activity. The timeline shows the offer revision and source when available.
Changing sellers clears the previous activity. Check the seller and customer
again before retrying an event.

The account panel shows only the selected customer’s events. The seller
overview can show all customers. If the server denies access to an account
timeline, XRM clears the old activity and checks your seller access again.

If the timeline is unavailable, ask the branch administrator to verify the
account’s commercial link. Editing the account’s custom fields cannot change
which customer’s activity appears.

A paid invoice can settle the original purchase only when it matches a
single order for the issuing seller. Replaying the same payment leaves one
settlement. A renewal or refund appears as a separate event. If an expected
event is missing, check the invoice status and the seller’s branch before
retrying.

## Selecting a product in a quote or order

The product picker lists active items from the signed-in branch. Choose an
item to use its catalog price and currency. Review any conflicting manual
edits before submitting. Public storefront entries cannot be linked to a
quote or order without an identified branch product.

If you enter a manual price and then switch products, XRM keeps the price
and asks you to review it. Selecting the original product clears the price
warning. A separate customer warning stays visible until you resolve it.
