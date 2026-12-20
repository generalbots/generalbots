use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationError {
    pub field_id: String,
    pub code: String,
}

#[derive(Default)]
pub struct TaxFixture {
    pub values: HashMap<String, String>,
    pub products: Vec<(String, String)>,
    pub summary_hidden: bool,
    pub status_state: String,
    pub status_html: String,
}

fn draft_fields(tab: &str) -> &'static [&'static str] {
    match tab {
        "nfe" => &[
            "nfeDestinatario",
            "nfeCfop",
            "nfeIcms",
            "nfeIpi",
            "nfePis",
            "nfeCofins",
        ],
        "nfse" => &[
            "nfseTomador",
            "nfseDescricao",
            "nfseValor",
            "nfseCodigoServico",
            "nfseIss",
        ],
        "cte" => &[
            "cteRemetente",
            "cteDestinatario",
            "cteOrigem",
            "cteDestino",
            "ctePeso",
            "cteValorFrete",
            "cteModalidade",
        ],
        _ => &[],
    }
}

impl TaxFixture {
    fn text_value(&self, id: &str) -> String {
        self.values
            .get(id)
            .map(|value| value.trim().to_string())
            .unwrap_or_default()
    }

    fn number_value(&self, id: &str) -> f64 {
        self.values
            .get(id)
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    pub fn snapshot(&self, tab: &str) -> Value {
        let mut map = serde_json::Map::new();
        for id in draft_fields(tab) {
            if let Some(value) = self.values.get(*id) {
                map.insert((*id).to_string(), Value::String(value.clone()));
            }
        }
        if tab == "nfe" && !self.products.is_empty() {
            let products = self
                .products
                .iter()
                .map(|(desc, value)| json!([desc, value]))
                .collect();
            map.insert("__products".to_string(), Value::Array(products));
        }
        Value::Object(map)
    }

    pub fn restore(&mut self, tab: &str, data: &Value) {
        let Some(object) = data.as_object() else {
            return;
        };
        for id in draft_fields(tab) {
            if let Some(value) = object.get(*id).and_then(Value::as_str) {
                self.values.insert((*id).to_string(), value.to_string());
            }
        }
        if tab != "nfe" {
            return;
        }
        let Some(products) = object.get("__products").and_then(Value::as_array) else {
            return;
        };
        self.products.clear();
        for pair in products {
            let desc = pair.get(0).and_then(Value::as_str).unwrap_or("").to_string();
            let value = pair.get(1).and_then(Value::as_str).unwrap_or("").to_string();
            self.products.push((desc, value));
        }
    }

    fn require(&self, errors: &mut Vec<ValidationError>, id: &str) {
        if self.text_value(id).is_empty() {
            errors.push(ValidationError {
                field_id: id.to_string(),
                code: "required".to_string(),
            });
        }
    }

    pub fn validate(&self, tab: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        match tab {
            "nfe" => {
                self.require(&mut errors, "nfeDestinatario");
                let cfop = self.text_value("nfeCfop");
                if cfop.is_empty() {
                    errors.push(ValidationError {
                        field_id: "nfeCfop".to_string(),
                        code: "required".to_string(),
                    });
                } else if cfop.len() != 4 || !cfop.bytes().all(|byte| byte.is_ascii_digit()) {
                    errors.push(ValidationError {
                        field_id: "nfeCfop".to_string(),
                        code: "format".to_string(),
                    });
                }
                let valid_product = self.products.iter().any(|(desc, value)| {
                    !desc.trim().is_empty()
                        && value
                            .trim()
                            .parse::<f64>()
                            .map(|number| number > 0.0)
                            .unwrap_or(false)
                });
                if !valid_product {
                    errors.push(ValidationError {
                        field_id: "nfeProdutosDesc".to_string(),
                        code: "products".to_string(),
                    });
                }
            }
            "nfse" => {
                self.require(&mut errors, "nfseTomador");
                self.require(&mut errors, "nfseDescricao");
                self.require(&mut errors, "nfseCodigoServico");
                if self.number_value("nfseValor") <= 0.0 {
                    errors.push(ValidationError {
                        field_id: "nfseValor".to_string(),
                        code: "amount".to_string(),
                    });
                }
            }
            "cte" => {
                self.require(&mut errors, "cteRemetente");
                self.require(&mut errors, "cteDestinatario");
                self.require(&mut errors, "cteOrigem");
                self.require(&mut errors, "cteDestino");
                if self.number_value("ctePeso") <= 0.0 {
                    errors.push(ValidationError {
                        field_id: "ctePeso".to_string(),
                        code: "weight".to_string(),
                    });
                }
            }
            _ => {}
        }
        errors
    }

    pub fn guard(&mut self, tab: &str) -> bool {
        let errors = self.validate(tab);
        if errors.is_empty() {
            self.summary_hidden = true;
            return true;
        }
        self.summary_hidden = false;
        self.status_state.clear();
        self.status_html.clear();
        false
    }

    pub fn set_state(&mut self, state: &str, detail: &str) {
        self.status_state = state.to_string();
        if state.is_empty() {
            self.status_html.clear();
            return;
        }
        let label = match state {
            "checking" => "Checking the document",
            "submitting" => "Submitting the document",
            "accepted" => "Document accepted",
            "rejected" => "Document rejected",
            "downloadable" => "Document available for download",
            _ => state,
        };
        let suffix = if detail.is_empty() {
            String::new()
        } else {
            format!("<span> {detail}</span>")
        };
        self.status_html = format!("<strong>{label}</strong>{suffix}");
    }
}

pub fn sped_unavailable_reason() -> String {
    "This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file.".to_string()
}

pub fn sped_no_periods() -> String {
    "No SPED period recorded \u{2014} this server cannot generate the file.".to_string()
}

pub fn sped_request_error(status: u16) -> String {
    if status == 401 || status == 403 {
        format!(
            "SPED records unavailable: sign in with permission to read tax data (HTTP {status})."
        )
    } else {
        format!(
            "SPED records unavailable: the server has no working SPED list route (HTTP {status})."
        )
    }
}
