//! Schema discovery for a connector (#3177).
//!
//! Discovery requests the stored base URL joined with every endpoint, so it
//! is the same SSRF surface as sync: each target is re-validated before the
//! request, including the Salesforce `describe` URL derived from it.

use super::*;

impl ConnectorEngine {
    pub fn discover_schema(
        conn: &mut PgConnection,
        id: Uuid,
        endpoint_name: Option<String>,
    ) -> Result<Vec<DiscoveredSchema>, String> {
        let config = Self::request_config(conn, id)?;
        let client = build_blocking_client(&config.auth_config)
            .map_err(|e| format!("Failed to build client: {e}"))?;

        let mut schemas = Vec::new();
        let base_url = config.auth_config.base_url.as_ref()
            .ok_or_else(|| "Base URL not configured".to_string())?;

        for ep in &config.endpoints {
            if let Some(ref filter) = endpoint_name {
                if &ep.name != filter { continue; }
            }

            let url = format!("{}{}", base_url.trim_end_matches('/'), ep.url);
            // #3177 — every discovered endpoint is a request target.
            crate::connector_guard::validate_http_target(&url)
                .map_err(|rejection| rejection.to_string())?;
            let schema = match config.connector_type {
                ConnectorType::Salesforce => {
                    let describe_url = url.replace("/query?", "/sobjects/")
                        .split('?').next().unwrap_or(&url).to_string() + "/describe";
                    crate::connector_guard::validate_http_target(&describe_url)
                        .map_err(|rejection| rejection.to_string())?;
                    let resp = client.get(&describe_url).send()
                        .map_err(|e| {
                            log::warn!("connector schema discovery failed: {e}");
                            "Schema discovery failed".to_string()
                        })?;
                    let body: serde_json::Value = resp.json().unwrap_or(serde_json::Value::Null);
                    if let Some(fields) = body["fields"].as_array() {
                        DiscoveredSchema {
                            object_name: ep.name.clone(),
                            fields: fields.iter().map(|f| SchemaField {
                                name: f["name"].as_str().unwrap_or("").to_string(),
                                field_type: f["type"].as_str().unwrap_or("string").to_string(),
                                required: f["nillable"].as_bool().map(|n| !n).unwrap_or(false),
                                max_length: f["length"].as_i64().map(|l| l as i32),
                                values: f["picklistValues"].as_array().map(|v| {
                                    v.iter().filter_map(|e| e["value"].as_str().map(String::from)).collect()
                                }),
                            }).collect(),
                            total_count: None,
                        }
                    } else { continue; }
                }
                _ => {
                    let resp = client.get(&url).send()
                        .map_err(|e| {
                            log::warn!("connector schema discovery failed: {e}");
                            "Schema discovery failed".to_string()
                        })?;
                    let body: serde_json::Value = resp.json().unwrap_or(serde_json::Value::Null);
                    let first_item = body.as_array().and_then(|a| a.first())
                        .or_else(|| body["data"].as_array().and_then(|a| a.first()))
                        .or_else(|| body["records"].as_array().and_then(|a| a.first()));

                    if let Some(item) = first_item {
                        DiscoveredSchema {
                            object_name: ep.name.clone(),
                            fields: item.as_object().map(|obj| {
                                obj.iter().map(|(k, v)| SchemaField {
                                    name: k.clone(),
                                    field_type: match v {
                                        serde_json::Value::String(_) => "string",
                                        serde_json::Value::Number(_) => "number",
                                        serde_json::Value::Bool(_) => "boolean",
                                        serde_json::Value::Array(_) => "array",
                                        serde_json::Value::Object(_) => "object",
                                        _ => "string",
                                    }.to_string(),
                                    required: false,
                                    max_length: None,
                                    values: None,
                                }).collect()
                            }).unwrap_or_else(Vec::new),
                            total_count: body["total_size"].as_i64()
                                .or_else(|| body["total"].as_i64())
                                .or_else(|| body["count"].as_i64()),
                        }
                    } else { continue; }
                }
            };
            schemas.push(schema);
        }

        Ok(schemas)
    }
}
