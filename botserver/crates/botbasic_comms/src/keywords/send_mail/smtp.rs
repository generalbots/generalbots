//! SMTP delivery for the chat `SEND MAIL` keyword (#3083).
//!
//! Configuration comes from [`super::smtp_config`]; this module only turns an
//! already resolved [`SmtpConfig`] into a message and delivers it. TLS is
//! chosen from the resolved mode so a private relay can opt out explicitly.

use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::path::Path;

use super::addresses::split_recipients;
use super::smtp_config::{SmtpConfig, TlsMode};

fn sanitise_header(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_string()
}

fn body_part(body: &str) -> SinglePart {
    let head = body.trim_start().to_ascii_lowercase();
    if head.starts_with("<!doctype") || head.starts_with("<html") || head.contains("</") {
        SinglePart::html(body.to_string())
    } else {
        SinglePart::plain(body.to_string())
    }
}

fn mime_for(file_name: &str) -> &'static str {
    match Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("csv") => "text/csv",
        Some("txt") => "text/plain",
        Some("html" | "htm") => "text/html",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

/// Reads one BASIC attachment path into a MIME part. A file that cannot be
/// read is an error, never a silently dropped attachment.
fn attachment_part(raw: &str) -> Result<SinglePart, String> {
    let path = Path::new(raw.trim());
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("invalid attachment path: {raw}"))?;
    let bytes =
        std::fs::read(path).map_err(|error| format!("attachment {raw} unreadable: {error}"))?;
    let mime = mime_for(name);
    let content_type = ContentType::parse(mime)
        .map_err(|error| format!("invalid attachment type {mime}: {error}"))?;
    Ok(Attachment::new(name.to_string()).body(bytes, content_type))
}

/// Delivers one message over SMTP. Returns the transport detail so the caller
/// can log it; the user only sees the catalogued, generic notice.
pub(super) fn deliver(
    config: &SmtpConfig,
    to: &str,
    subject: &str,
    body: &str,
    attachments: &[String],
) -> Result<(), String> {
    let mut parts = Vec::new();
    for path in attachments {
        parts.push(attachment_part(path)?);
    }
    deliver_parts(config, to, subject, body, parts)
}

/// Delivers a message with one in-memory attachment (used by the channel
/// `SEND FILE` path, which already holds the bytes).
pub(super) fn deliver_with_file(
    config: &SmtpConfig,
    to: &str,
    subject: &str,
    body: &str,
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let content_type = ContentType::parse(mime_for(file_name))
        .map_err(|error| format!("invalid attachment type: {error}"))?;
    let part = Attachment::new(file_name.to_string()).body(bytes, content_type);
    deliver_parts(config, to, subject, body, vec![part])
}

fn deliver_parts(
    config: &SmtpConfig,
    to: &str,
    subject: &str,
    body: &str,
    extra: Vec<SinglePart>,
) -> Result<(), String> {
    let from: Mailbox = config
        .from
        .parse()
        .map_err(|error| format!("invalid smtp_from: {error}"))?;

    let mut builder = Message::builder()
        .from(from)
        .subject(sanitise_header(subject));

    let mut recipients = 0usize;
    for recipient in split_recipients(to) {
        let mailbox: Mailbox = recipient
            .parse()
            .map_err(|error| format!("invalid recipient {recipient}: {error}"))?;
        builder = builder.to(mailbox);
        recipients += 1;
    }
    if recipients == 0 {
        return Err("no valid recipient".to_string());
    }

    let email = if extra.is_empty() {
        builder
            .singlepart(body_part(body))
            .map_err(|error| format!("message build failed: {error}"))?
    } else {
        let mut mixed = MultiPart::mixed().singlepart(body_part(body));
        for part in extra {
            mixed = mixed.singlepart(part);
        }
        builder
            .multipart(mixed)
            .map_err(|error| format!("message build failed: {error}"))?
    };

    let transport = match config.tls {
        TlsMode::Plain => SmtpTransport::builder_dangerous(&config.host),
        TlsMode::Implicit => SmtpTransport::relay(&config.host)
            .map_err(|error| format!("SMTP relay rejected: {error}"))?,
        TlsMode::StartTls => SmtpTransport::starttls_relay(&config.host)
            .map_err(|error| format!("SMTP relay rejected: {error}"))?,
    };
    let mut transport = transport.port(config.port);
    if !config.username.is_empty() {
        transport = transport.credentials(Credentials::new(
            config.username.clone(),
            config.password.clone(),
        ));
    }

    transport
        .build()
        .send(&email)
        .map(|_| ())
        .map_err(|error| format!("SMTP send failed: {error}"))
}
