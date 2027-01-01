# Lists

Lists manages contact groups for the active branch. A static list stores
memberships. A dynamic list stores a rule that runs against XRM contacts.

## Import and maintain a static list

1. Choose **New List**, enter a name, select **Static** and create the list.
2. Choose **Import**, select the target list and upload a CSV with the columns
   `Name,Email`. Quote names containing commas or line breaks. Use two double
   quotes for a quotation mark inside a quoted field.
3. Review included, duplicate, suppressed and invalid rows before importing.
   The preview checks the file and existing members. The server also checks
   branch suppressions when adding contacts.
4. Open **Members** to remove a contact. Removal preserves the contact and
   other memberships. Reload to confirm the change.
5. Use **Export** on the list card to download `Name,Email,Subscribed`.
   The toolbar export contains the list catalog.

## Preview a dynamic segment

Open **Segment builder**, add a condition such as **Email → contains** and
enter a value. Choose whether all or any conditions must match. Review the
eligible count, suppressed count and sample names, then choose **Save as list**.
A live zero means no eligible contacts matched. A missing count means the
rule is incomplete or the preview could not run. A sample estimate is labeled
separately. A denied preview never substitutes sample data.

## Use a list in Campaign Studio

Choose **New Campaign** and select the list under **Audience**. Check the
eligible count and consent exclusions before proceeding. The number in the
selector is the stored membership count. A saved dynamic rule can show zero
stored members and still return eligible contacts in the live preview.
Selecting an audience does not send a message.

## Sample data and scope

The Lists common pack runs with `botserver sampledata enable --branch <uuid> --yes`
on an authorized sample branch. The development demo startup seed uses the
same pack for the dedicated sample tenant. Repeating the seed preserves
existing fixture rows. Startup respects a disabled sample run.

**Orion 4751** has five fictional members. **Orion 4751 Δ** matches their
branch-specific email domain in XRM. Orion 5 is unsubscribed and has an
email suppression entry. Both audiences should preview four eligible contacts
and one exclusion. The pack creates no campaign, delivery job or recipient queue.

Lists, memberships, XRM candidates and opt-outs are scoped to the active
branch. The sample ledger tracks the two lists, five marketing contacts, five
XRM contacts and one suppression. Membership links follow their parent records
on cleanup. Disabling sample data applies to the branch pack as a whole.
