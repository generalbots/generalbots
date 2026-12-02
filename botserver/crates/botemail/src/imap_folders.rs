//! Canonical folder ids ↔ Stalwart mailbox names.
//!
//! The suite and `email_messages.folder` use canonical ids (`INBOX`, `Sent`,
//! `Drafts`, `Trash`, `Junk Mail`) while the IMAP server names the same
//! mailboxes `INBOX`, `Sent Items`, `Drafts`, `Deleted Items` and
//! `Junk Mail`. Selecting a canonical id directly answered `Mailbox does not
//! exist`, so every reader (list, poller, attachment fetch) maps it here
//! (#3075).

/// Maps a canonical folder id (or an already-correct mailbox name) to the
/// mailbox name the IMAP server expects. Unknown names are returned unchanged.
pub fn imap_folder_name(folder: &str) -> String {
    match folder.trim().to_ascii_lowercase().as_str() {
        "inbox" => "INBOX",
        "sent" | "sent items" => "Sent Items",
        "draft" | "drafts" => "Drafts",
        "trash" | "deleted" | "deleted items" => "Deleted Items",
        "spam" | "junk" | "junk mail" => "Junk Mail",
        "archive" => "Archive",
        _ => return folder.to_string(),
    }
    .to_string()
}

/// The mailbox a sent copy is appended to.
pub const SENT_MAILBOX: &str = "Sent Items";

/// The canonical folder id stored in `email_messages.folder` for sent mail.
pub const SENT_FOLDER: &str = "Sent";

#[cfg(test)]
mod tests {
    use super::imap_folder_name;

    #[test]
    fn canonical_ids_map_to_stalwart_mailboxes() {
        assert_eq!(imap_folder_name("sent"), "Sent Items");
        assert_eq!(imap_folder_name("Sent"), "Sent Items");
        assert_eq!(imap_folder_name("DRAFTS"), "Drafts");
        assert_eq!(imap_folder_name("trash"), "Deleted Items");
        assert_eq!(imap_folder_name("spam"), "Junk Mail");
        assert_eq!(imap_folder_name("Inbox"), "INBOX");
        assert_eq!(imap_folder_name("INBOX"), "INBOX");
        assert_eq!(imap_folder_name("Custom"), "Custom");
    }
}
