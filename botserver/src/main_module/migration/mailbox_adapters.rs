//! Read-only mailbox source adapters for migration jobs.
//!
//! The adapters return provider-neutral records. They do not persist messages,
//! schedule retries, or own job state; those responsibilities belong to the
//! migration coordinator. Credentials are accepted by constructors and are
//! never part of serializable/debuggable records or error messages.

use chrono::{DateTime, Utc};
use mailparse::MailHeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const GRAPH_ROOT: &str = "https://graph.microsoft.com/v1.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailboxDescriptor {
    pub source_id: String,
    pub address: Option<String>,
    pub display_name: Option<String>,
    pub kind: MailboxKind,
    pub is_archive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailboxKind {
    User,
    Shared,
    Resource,
    Archive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderDescriptor {
    pub source_id: String,
    pub parent_id: Option<String>,
    pub display_name: String,
    pub canonical_name: Option<String>,
    pub total_items: Option<u64>,
    pub unread_items: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMessage {
    pub source_id: String,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub conversation_id: Option<String>,
    pub folder_id: String,
    pub subject: Option<String>,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub received_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub is_read: bool,
    pub is_flagged: bool,
    pub categories: Vec<String>,
    pub body_text: Option<String>,
    pub body_html: Option<String>,
    /// Provider-native payload for attachment metadata and fidelity fields.
    /// Consumers must apply mailbox/message size limits before downloading.
    pub provider_metadata: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaPage<T> {
    pub items: Vec<T>,
    /// Opaque provider cursor; store it only in the tenant-scoped job checkpoint.
    pub next_cursor: Option<String>,
    pub complete: bool,
}

/// Read-only Microsoft Graph adapter. `access_token` must be an app/delegated
/// token obtained server-side with mailbox read scopes.
pub struct GraphMailboxAdapter {
    client: reqwest::Client,
    access_token: String,
}

impl GraphMailboxAdapter {
    pub fn new(access_token: String) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .https_only(true)
            .build()
            .map_err(|_| "could not initialize Graph mailbox client".to_string())?;
        Ok(Self {
            client,
            access_token,
        })
    }

    /// Discovers user, shared and resource mailboxes visible to the granted
    /// token. Archive mailboxes are represented by their own Graph mailbox id
    /// when explicitly supplied to `discover_folders` by the coordinator.
    pub async fn discover_mailboxes(&self) -> Result<Vec<MailboxDescriptor>, String> {
        let mut url = format!("{GRAPH_ROOT}/users?$select=id,displayName,mail,userType&$top=100");
        let mut mailboxes = Vec::new();
        loop {
            let page = self.graph_get(&url).await?;
            for row in value_array(&page, "value") {
                let id = string_field(row, "id");
                if id.is_empty() {
                    continue;
                }
                let user_type = string_field(row, "userType");
                let name = string_field(row, "displayName");
                let kind = if user_type.eq_ignore_ascii_case("shared") {
                    MailboxKind::Shared
                } else if name.to_ascii_lowercase().contains("room")
                    || name.to_ascii_lowercase().contains("equipment")
                {
                    MailboxKind::Resource
                } else {
                    MailboxKind::User
                };
                mailboxes.push(MailboxDescriptor {
                    source_id: id,
                    address: optional_string(row, "mail"),
                    display_name: optional_string(row, "displayName"),
                    kind,
                    is_archive: false,
                });
            }
            match optional_string(&page, "@odata.nextLink") {
                Some(next) => url = checked_graph_url(&next)?,
                None => break,
            }
        }
        Ok(mailboxes)
    }

    pub async fn discover_folders(
        &self,
        mailbox_id: &str,
    ) -> Result<Vec<FolderDescriptor>, String> {
        let mailbox = url_segment(mailbox_id);
        let mut url = format!("{GRAPH_ROOT}/users/{mailbox}/mailFolders?includeHiddenFolders=true&$top=100");
        let mut folders = Vec::new();
        loop {
            let page = self.graph_get(&url).await?;
            for row in value_array(&page, "value") {
                let id = string_field(row, "id");
                if id.is_empty() {
                    continue;
                }
                let name = string_field(row, "displayName");
                folders.push(FolderDescriptor {
                    source_id: id,
                    parent_id: optional_string(row, "parentFolderId"),
                    canonical_name: canonical_folder(&name).map(str::to_string),
                    display_name: name,
                    total_items: optional_u64(row, "totalItemCount"),
                    unread_items: optional_u64(row, "unreadItemCount"),
                });
            }
            match optional_string(&page, "@odata.nextLink") {
                Some(next) => url = checked_graph_url(&next)?,
                None => break,
            }
        }
        Ok(folders)
    }

    /// Fetches one folder's initial or delta page. Pass the saved Graph
    /// `@odata.deltaLink` on subsequent passes. Message bodies and attachment
    /// metadata remain provider-native in `provider_metadata`.
    pub async fn delta_messages(
        &self,
        mailbox_id: &str,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<DeltaPage<MailMessage>, String> {
        let url = match cursor {
            Some(cursor) => checked_graph_url(cursor)?,
            None => format!(
                "{GRAPH_ROOT}/users/{}/mailFolders/{}/messages/delta?$top=50&$select=id,internetMessageId,inReplyTo,subject,from,toRecipients,ccRecipients,receivedDateTime,sentDateTime,isRead,flag,categories,conversationId,body,hasAttachments",
                url_segment(mailbox_id), url_segment(folder_id)
            ),
        };
        let page = self.graph_get(&url).await?;
        let items = value_array(&page, "value")
            .iter()
            .map(|item| graph_message(item, folder_id))
            .collect();
        let next = optional_string(&page, "@odata.nextLink");
        let delta = optional_string(&page, "@odata.deltaLink");
        Ok(DeltaPage {
            items,
            next_cursor: next.clone().or(delta.clone()),
            complete: next.is_none() && delta.is_some(),
        })
    }

    async fn graph_get(&self, url: &str) -> Result<Value, String> {
        let response = self
            .client
            .get(url)
            .bearer_auth(&self.access_token)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| "Graph mailbox request failed".to_string())?;
        if !response.status().is_success() {
            return Err(format!("Graph mailbox request returned HTTP {}", response.status().as_u16()));
        }
        response
            .json()
            .await
            .map_err(|_| "Graph mailbox response was invalid".to_string())
    }
}

/// Percent-encodes an opaque source id as one URL path segment.
fn url_segment(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn checked_graph_url(value: &str) -> Result<String, String> {
    let parsed = url::Url::parse(value).map_err(|_| "Graph returned an invalid page cursor".to_string())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("graph.microsoft.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Graph returned an untrusted page cursor".to_string());
    }
    Ok(parsed.to_string())
}

fn value_array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn string_field(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn optional_string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

fn optional_u64(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(Value::as_u64)
}

fn canonical_folder(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "inbox" => Some("Inbox"),
        "sent items" | "sent" => Some("Sent"),
        "drafts" | "draft" => Some("Drafts"),
        "deleted items" | "trash" => Some("Trash"),
        "junk email" | "junk" | "spam" => Some("Junk"),
        "archive" => Some("Archive"),
        _ => None,
    }
}

fn graph_message(item: &Value, folder_id: &str) -> MailMessage {
    let body = item.get("body").unwrap_or(&Value::Null);
    let body_type = string_field(body, "contentType");
    let content = optional_string(body, "content");
    let (body_text, body_html) = if body_type.eq_ignore_ascii_case("html") {
        (None, content)
    } else {
        (content, None)
    };
    let from = item.pointer("/from/emailAddress/address").and_then(Value::as_str).map(str::to_string);
    let recipients = |key: &str| -> Vec<String> {
        item.get(key).and_then(Value::as_array).into_iter().flatten()
            .filter_map(|r| r.pointer("/emailAddress/address").and_then(Value::as_str).map(str::to_string)).collect()
    };
    let flagged = item.pointer("/flag/flagStatus").and_then(Value::as_str)
        .map(|status| status.eq_ignore_ascii_case("flagged")).unwrap_or(false);
    let categories = item.get("categories").and_then(Value::as_array).into_iter().flatten()
        .filter_map(Value::as_str).map(str::to_string).collect();
    let received_at = optional_string(item, "receivedDateTime").and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|d| d.with_timezone(&Utc));
    let sent_at = optional_string(item, "sentDateTime").and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|d| d.with_timezone(&Utc));
    let mut metadata = BTreeMap::new();
    if let Some(has) = item.get("hasAttachments") { metadata.insert("has_attachments".into(), has.clone()); }
    MailMessage {
        source_id: string_field(item, "id"),
        message_id: optional_string(item, "internetMessageId"),
        in_reply_to: optional_string(item, "inReplyTo"),
        references: Vec::new(),
        conversation_id: optional_string(item, "conversationId"),
        folder_id: folder_id.to_string(),
        subject: optional_string(item, "subject"),
        from,
        to: recipients("toRecipients"),
        cc: recipients("ccRecipients"),
        received_at,
        sent_at,
        is_read: item.get("isRead").and_then(Value::as_bool).unwrap_or(false),
        is_flagged: flagged,
        categories,
        body_text,
        body_html,
        provider_metadata: metadata,
    }
}

/// Read-only IMAP adapter for Gmail and standard IMAP sources. IMAP operations
/// are blocking, so callers must run them on their blocking worker pool.
#[cfg(feature = "mail")]
pub struct ImapMailboxAdapter {
    host: String,
    port: u16,
    auth: botemail::imap_auth::ImapAuth,
}

#[cfg(feature = "mail")]
impl ImapMailboxAdapter {
    pub fn new(host: String, port: u16, auth: botemail::imap_auth::ImapAuth) -> Self {
        Self { host, port, auth }
    }

    pub fn discover_folders(&self) -> Result<Vec<FolderDescriptor>, String> {
        let mut session = botemail::imap_auth::open_session(&self.host, self.port, &self.auth)?;
        let result = session
            .list(None, Some("*"))
            .map_err(|_| "IMAP folder discovery failed".to_string())?
            .iter()
            .map(|folder| {
                let name = folder.name().to_string();
                FolderDescriptor {
                    source_id: name.clone(),
                    parent_id: folder.delimiter().and_then(|delimiter| {
                        name.rfind(delimiter).map(|index| name[..index].to_string())
                    }),
                    canonical_name: canonical_folder(&name).map(str::to_string),
                    display_name: name,
                    total_items: None,
                    unread_items: None,
                }
            })
            .collect();
        let _ = session.logout();
        Ok(result)
    }

    /// Fetches one UID and parses its MIME envelope without changing message
    /// flags. Attachment bytes are intentionally left to a bounded streaming
    /// transfer step in the migration coordinator.
    pub fn fetch_message(&self, folder: &str, uid: u32) -> Result<Option<MailMessage>, String> {
        let mut session = botemail::imap_auth::open_session(&self.host, self.port, &self.auth)?;
        session.examine(folder).map_err(|_| "IMAP folder selection failed".to_string())?;
        let fetched = session
            .uid_fetch(uid.to_string(), "(BODY.PEEK[] FLAGS)")
            .map_err(|_| "IMAP message fetch failed".to_string())?;
        let Some(message) = fetched.iter().find(|message| message.uid == Some(uid)) else {
            let _ = session.logout();
            return Ok(None);
        };
        let Some(raw) = message.body() else {
            let _ = session.logout();
            return Err("IMAP message did not include its body".to_string());
        };
        let parsed = mailparse::parse_mail(raw)
            .map_err(|_| "IMAP message MIME could not be parsed".to_string())?;
        let header = |name: &str| parsed.headers.get_first_value(name);
        let flags: Vec<String> = message.flags().into_iter().map(|flag| flag.to_string()).collect();
        let body = parsed.get_body().ok();
        let content_type = parsed.ctype.mimetype.to_ascii_lowercase();
        let (body_text, body_html) = if content_type == "text/html" {
            (None, body)
        } else {
            (body, None)
        };
        let date = header("Date")
            .and_then(|value| DateTime::parse_from_rfc2822(&value).ok())
            .map(|value| value.with_timezone(&Utc));
        let references = header("References")
            .map(|value| value.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        let to = header("To").into_iter().flat_map(|value| split_mailboxes(&value)).collect();
        let cc = header("Cc").into_iter().flat_map(|value| split_mailboxes(&value)).collect();
        let mut metadata = BTreeMap::new();
        metadata.insert("imap_uid".into(), Value::from(uid));
        metadata.insert("imap_flags".into(), Value::from(flags.clone()));
        let output = MailMessage {
            source_id: uid.to_string(),
            message_id: header("Message-ID"),
            in_reply_to: header("In-Reply-To"),
            references,
            conversation_id: None,
            folder_id: folder.to_string(),
            subject: header("Subject"),
            from: header("From"),
            to,
            cc,
            received_at: None,
            sent_at: date,
            is_read: flags.iter().any(|flag| flag.eq_ignore_ascii_case("Seen")),
            is_flagged: flags.iter().any(|flag| flag.eq_ignore_ascii_case("Flagged")),
            categories: Vec::new(),
            body_text,
            body_html,
            provider_metadata: metadata,
        };
        let _ = session.logout();
        Ok(Some(output))
    }
}

#[cfg(feature = "mail")]
fn split_mailboxes(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect()
}
