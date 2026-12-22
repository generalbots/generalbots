//! Browser errors come from an untrusted client. Only closed categories and
//! numeric fields can enter logs. Serde ignores legacy URLs, stacks, messages,
//! user agents and arbitrary context without retaining those strings.

use serde::Deserialize;
use std::fmt;

#[derive(Debug, Default, Deserialize)]
enum Kind {
    Error,
    TypeError,
    SyntaxError,
    ReferenceError,
    RangeError,
    URIError,
    NetworkError,
    SecurityError,
    AbortError,
    TimeoutError,
    Navigation,
    #[serde(alias = "unhandledrejection")]
    UnhandledRejection,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
pub struct ClientDiagnostic {
    #[serde(default, rename = "type", alias = "source")]
    kind: Kind,
    lineno: Option<u32>,
    colno: Option<u32>,
    http_status: Option<u16>,
}

impl fmt::Display for ClientDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.kind)?;
        if let Some(line) = self.lineno {
            write!(f, " line={line}")?;
            if let Some(column) = self.colno {
                write!(f, " column={column}")?;
            }
        }
        if let Some(status @ 100..=599) = self.http_status {
            write!(f, " http_status={status}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_reports_do_not_echo_any_client_strings() -> Result<(), serde_json::Error> {
        let data = serde_json::json!({
            "source": "Error\r\nforged",
            "message": "raw value",
            "url": "https://example.test/?private=value",
            "stack": "stack trace",
            "timestamp": "forged",
            "user_agent": "metadata",
            "http_status": 999
        });
        let diagnostic: ClientDiagnostic = serde_json::from_value(data)?;
        assert_eq!(diagnostic.to_string(), "Other");
        Ok(())
    }

    #[test]
    fn typed_reports_keep_location_and_status() -> Result<(), serde_json::Error> {
        let diagnostic: ClientDiagnostic = serde_json::from_str(
            r#"{"type":"TypeError","lineno":35,"colno":6,"http_status":503}"#,
        )?;
        assert_eq!(
            diagnostic.to_string(),
            "TypeError line=35 column=6 http_status=503"
        );
        Ok(())
    }
}
