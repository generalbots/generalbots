//! Portable Slides calculations. Previews never authorize or persist a write.
pub mod captions;
pub mod picture;
pub mod sections;
pub mod theme;

#[cfg(target_arch = "wasm32")]
mod wasm;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub protocol: u32,
    pub request_id: String,
    pub session_id: String,
    pub revision: u64,
    pub sequence: u64,
    pub op: String,
    pub input: Value,
}

/// The same bounded envelope is consumed by native HTTP and the WASM worker.
pub fn process(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err("message-too-large".into());
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| "invalid-request")?;
    if request.protocol != 1 {
        return Err("unsupported-protocol".into());
    }
    if request.request_id.is_empty()
        || request.request_id.len() > 128
        || request.session_id.is_empty()
        || request.session_id.len() > 128
    {
        return Err("invalid-identity".into());
    }
    let result = match request.op.as_str() {
        "capabilities" => Ok(json!([
            "captions",
            "theme",
            "picture",
            "sections",
            "plan_section_membership"
        ])),
        "captions" => captions::dispatch(request.input),
        "theme" => theme::dispatch(request.input),
        "picture" => picture::dispatch(request.input),
        "sections" | "plan_section_membership" => sections::dispatch(request.input),
        _ => Err("unsupported-operation".into()),
    };
    let response = match result {
        Ok(output) => json!({"output": output}),
        Err(code) => json!({"error": code}),
    };
    let mut response = response;
    response["protocol"] = json!(1);
    response["request_id"] = json!(request.request_id);
    response["session_id"] = json!(request.session_id);
    response["revision"] = json!(request.revision);
    response["sequence"] = json!(request.sequence);
    response["save"] = json!("not-saved");
    let encoded = serde_json::to_vec(&response).map_err(|_| "encoding-failed")?;
    if encoded.len() > MAX_MESSAGE_BYTES {
        return Err("message-too-large".into());
    }
    Ok(encoded)
}
