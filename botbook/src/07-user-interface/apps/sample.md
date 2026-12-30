# Sample data

Use a dedicated demonstration workspace. The common app package supplies
branch records such as contacts, orders and calendars. Ten overlays add
scenario records to the same package. App coverage belongs to the common
package, so it does not require another industry selection.

## Inspect and enable

Run `botserver sampledata preview` to see the common modules, their tables,
the overlays, and any unavailable features. The default target is the
dedicated sample branch. Preview leaves the database unchanged.

Run `botserver sampledata enable --yes --overlay all` to prepare that branch.
To try a single overlay, replace `all` with a name from preview. Run
`botserver sampledata status` to inspect registered records. Repeating enable
reuses the sample bot. A skipped module needs attention even if other modules
finished successfully.

## What each layer owns

- The common package prepares shared database records. Point of sale and
  Retail can be prepared before their first browser visit.
- An overlay adds its own registered rows. For example, the documents
  overlay adds a scenario to the shared Office data.
- Settings → Sample provides the industry and language choices for a sample
  workday. The workday packs supply Drive documents, trackers and messages.
- Some demonstrations use local browser state or a runtime fixture. The
  [Events](events.md) replay example lives in the gateway's memory.
- Blocked actions such as sending campaigns, charging a payment method,
  provisioning a VM or creating real credentials stay outside the sample pack.

## Remove a sample

Run `botserver sampledata disable --overlay documents` to remove only the
documents overlay. Run `botserver sampledata disable` without an overlay to
clear the registered pack. Review any edited or referenced rows reported by
the command. Keep operator edits unless you have checked that they can be
discarded. Clearing the pack leaves the sample workspace and accounts in place.
