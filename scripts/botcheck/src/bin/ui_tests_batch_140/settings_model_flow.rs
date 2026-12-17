//! Runtime provider-picker model for `issue_4174_settings_model_providers_offline.js`.

use serde_json::{json, Map, Value};

const PROVIDERS: &[(&str, &str, &[&str])] = &[
    ("openai", "https://api.openai.com/v1/chat/completions", &["gpt-5.6-sol", "gpt-5-mini"]),
    ("anthropic", "https://api.anthropic.com", &["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5"]),
    ("gemini", "https://generativelanguage.googleapis.com", &["gemini-3.5-flash", "gemini-2.5-pro"]),
    ("xai", "https://api.x.ai/v1/chat/completions", &["grok-4"]),
    ("meta", "https://api.llama.com/compat/v1/chat/completions", &["Llama-4-Maverick-17B-128E-Instruct-FP8"]),
    ("mistral", "https://api.mistral.ai/v1/chat/completions", &["mistral-large-latest", "mistral-small-latest"]),
    ("deepseek", "https://api.deepseek.com/chat/completions", &["deepseek-chat", "deepseek-reasoner"]),
    ("qwen", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/chat/completions", &["qwen-plus", "qwen-max"]),
    ("kimi", "https://api.moonshot.ai/v1/chat/completions", &["kimi-latest"]),
    ("zhipu", "https://api.z.ai/api/paas/v4/chat/completions", &["glm-5.2", "glm-4.6"]),
    ("hunyuan", "https://api.hunyuan.cloud.tencent.com/v1/chat/completions", &["hunyuan-turbos-latest"]),
    ("minimax", "https://api.minimax.io/v1/chat/completions", &["MiniMax-M2"]),
    ("openrouter", "https://openrouter.ai/api/v1/chat/completions", &["openrouter/auto"]),
    ("groq", "https://api.groq.com/openai/v1/chat/completions", &["llama-3.3-70b-versatile"]),
];

#[derive(Clone, Debug)]
struct Config {
    mode: String,
    endpoint: String,
    endpoint_host: String,
    model: String,
    has_key: bool,
    has_account_key: bool,
}

fn host_of(value: &str) -> String {
    let without_scheme = match value.split_once("://") {
        Some((_, rest)) => rest,
        None => value,
    };
    let authority = without_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    authority.split(':').next().unwrap_or("").to_lowercase()
}

fn provider_by_id(id: &str) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    PROVIDERS.iter().find(|entry| entry.0 == id)
}

fn current_provider_id(cfg: &Config) -> String {
    if cfg.mode != "own_key" {
        return String::new();
    }
    let host = if !cfg.endpoint_host.is_empty() {
        cfg.endpoint_host.to_lowercase()
    } else {
        host_of(&cfg.endpoint)
    };
    for entry in PROVIDERS {
        if host_of(entry.1) == host {
            return entry.0.to_string();
        }
    }
    "org".to_string()
}

fn render_options(
    fetched: &[String],
    saved_model: &str,
    current_sel: &str,
    manual: &str,
) -> (Vec<String>, String, bool) {
    let mut merged: Vec<String> = fetched.to_vec();
    if !saved_model.is_empty() && !merged.iter().any(|item| item == saved_model) {
        merged.push(saved_model.to_string());
    }
    if !current_sel.is_empty()
        && current_sel != "__other"
        && !merged.iter().any(|item| item == current_sel)
    {
        merged.insert(0, current_sel.to_string());
    }
    if merged.is_empty() {
        return (vec!["__other".to_string()], "__other".to_string(), false);
    }
    let manual_text = manual.trim();
    let keep_other = current_sel == "__other" && !manual_text.is_empty();
    let picked = if keep_other {
        "__other".to_string()
    } else if !current_sel.is_empty()
        && current_sel != "__other"
        && merged.iter().any(|item| item == current_sel)
    {
        current_sel.to_string()
    } else if !saved_model.is_empty() && merged.iter().any(|item| item == saved_model) {
        saved_model.to_string()
    } else {
        merged[0].clone()
    };
    let mut options = merged;
    options.push("__other".to_string());
    let other_hidden = picked != "__other";
    (options, picked, other_hidden)
}

struct ProviderFlow {
    provider_id: String,
    provider_known: bool,
    stored_key: bool,
    url: String,
    saved_model: String,
    selected: String,
    options: Vec<String>,
    other_hidden: bool,
    other_value: String,
    key_field: String,
    models_calls: Vec<Value>,
    test_calls: Vec<Value>,
    saved: Vec<Value>,
    message: Option<String>,
    reachable: bool,
    responded: bool,
    latency_ms: i64,
}

impl ProviderFlow {
    fn open(cfg: Config, fetched: &[String], latency_ms: i64) -> Self {
        let provider_id = current_provider_id(&cfg);
        let provider = provider_by_id(&provider_id);
        let provider_known = provider.is_some();
        let saved_model = if !cfg.model.is_empty() {
            cfg.model.clone()
        } else {
            String::new()
        };
        let saved_endpoint = if !cfg.endpoint.is_empty() {
            cfg.endpoint.clone()
        } else {
            cfg.endpoint_host.clone()
        };
        let stored_key = cfg.has_key || cfg.has_account_key;
        let url = match provider {
            Some((_, provider_url, _)) => (*provider_url).to_string(),
            None => saved_endpoint.clone(),
        };
        let mut models: Vec<String> = match provider {
            Some((_, _, default_models)) => default_models
                .iter()
                .map(|model| (*model).to_string())
                .collect(),
            None => Vec::new(),
        };
        if !saved_model.is_empty() && !models.iter().any(|item| item == &saved_model) {
            models.insert(0, saved_model.clone());
        }
        let initial = if !saved_model.is_empty() {
            saved_model.clone()
        } else if !models.is_empty() {
            models[0].clone()
        } else {
            "__other".to_string()
        };
        let mut options = models;
        options.push("__other".to_string());
        let other_hidden = initial != "__other";
        let mut flow = Self {
            provider_id,
            provider_known,
            stored_key,
            url,
            saved_model,
            selected: initial,
            options,
            other_hidden,
            other_value: String::new(),
            key_field: String::new(),
            models_calls: Vec::new(),
            test_calls: Vec::new(),
            saved: Vec::new(),
            message: None,
            reachable: true,
            responded: true,
            latency_ms,
        };
        if (!saved_endpoint.is_empty() || provider_known) && (stored_key || !provider_known) {
            flow.load_models(fetched);
        }
        flow
    }

    fn load_models(&mut self, fetched: &[String]) {
        let mut request = Map::new();
        request.insert("id".to_string(), json!(self.provider_id));
        request.insert("url".to_string(), json!(self.url));
        if !self.key_field.trim().is_empty() {
            request.insert("api_key".to_string(), json!(self.key_field.trim()));
        }
        self.models_calls.push(Value::Object(request));
        let (options, picked, hidden) = render_options(
            fetched,
            &self.saved_model,
            &self.selected,
            &self.other_value,
        );
        self.options = options;
        self.selected = picked;
        self.other_hidden = hidden;
    }

    fn select_other(&mut self, manual: &str) {
        self.selected = "__other".to_string();
        self.other_hidden = false;
        self.other_value = manual.to_string();
    }

    fn current_model(&self) -> String {
        if self.selected != "__other" {
            self.selected.clone()
        } else {
            self.other_value.trim().to_string()
        }
    }

    fn valid(&self) -> bool {
        if self.url.trim().is_empty() || self.current_model().is_empty() {
            return false;
        }
        if self.provider_known && self.key_field.trim().is_empty() && !self.stored_key {
            return false;
        }
        true
    }

    fn save(&mut self) -> Option<Value> {
        if !self.valid() {
            return None;
        }
        let mut body = Map::new();
        body.insert("mode".to_string(), json!("own_key"));
        body.insert("endpoint".to_string(), json!(self.url));
        body.insert("model".to_string(), json!(self.current_model()));
        if self.provider_known {
            body.insert("provider".to_string(), json!(self.provider_id));
        }
        if !self.key_field.trim().is_empty() {
            body.insert("api_key".to_string(), json!(self.key_field.trim()));
        }
        let value = Value::Object(body);
        self.saved.push(value.clone());
        self.key_field.clear();
        Some(value)
    }

    fn test_connection(&mut self, fetched: &[String]) -> Option<Value> {
        if !self.valid() {
            return None;
        }
        let endpoint = match provider_by_id(&self.provider_id) {
            Some((_, url, _)) => (*url).to_string(),
            None => self.url.clone(),
        };
        let mut body = Map::new();
        body.insert("endpoint".to_string(), json!(endpoint));
        body.insert("model".to_string(), json!(self.current_model()));
        if !self.key_field.trim().is_empty() {
            body.insert("api_key".to_string(), json!(self.key_field.trim()));
        }
        let value = Value::Object(body);
        self.test_calls.push(value.clone());
        self.message = Some(if self.reachable && self.responded {
            format!("Reachable, latency {} ms", self.latency_ms)
        } else {
            "Failed: test".to_string()
        });
        if !self.key_field.trim().is_empty() || !self.provider_known || self.stored_key {
            self.load_models(fetched);
        }
        Some(value)
    }
}

fn has_property(value: &Value, key: &str) -> bool {
    match value.as_object() {
        Some(map) => map.contains_key(key),
        None => false,
    }
}

#[test]
fn settings_org_provider_merges_saved_model_and_uses_stored_key() {
    let cfg = Config {
        mode: "own_key".to_string(),
        endpoint: "https://llm.internal.example/v1/chat/completions".to_string(),
        endpoint_host: "llm.internal.example".to_string(),
        model: "saved-org-model".to_string(),
        has_key: true,
        has_account_key: false,
    };
    let fetched = vec!["org-model-a".to_string(), "org-model-b".to_string()];
    let mut flow = ProviderFlow::open(cfg, &fetched, 42);
    assert_eq!(flow.provider_id, "org");
    assert_eq!(
        flow.url, "https://llm.internal.example/v1/chat/completions",
        "saved organization URL is prefilled"
    );
    assert!(flow.models_calls.iter().any(|request| {
        request.get("id").and_then(Value::as_str) == Some("org")
            && request.get("url").and_then(Value::as_str)
                == Some("https://llm.internal.example/v1/chat/completions")
            && !has_property(request, "api_key")
    }));
    assert!(flow.options.iter().any(|item| item == "org-model-a"));
    assert!(flow.options.iter().any(|item| item == "org-model-b"));
    assert!(flow.options.iter().any(|item| item == "saved-org-model"));
    assert_eq!(flow.selected, "saved-org-model");
    assert!(flow.options.iter().any(|item| item == "__other"));

    flow.select_other("manual-org-model");
    assert!(!flow.other_hidden, "choosing Other model reveals manual entry");
    let saved = flow.save();
    let Some(saved_body) = saved else {
        assert!(false, "manual model save should succeed");
        return;
    };
    assert_eq!(flow.saved.len(), 1);
    assert_eq!(saved_body.get("mode").and_then(Value::as_str), Some("own_key"));
    assert_eq!(
        saved_body.get("endpoint").and_then(Value::as_str),
        Some("https://llm.internal.example/v1/chat/completions")
    );
    assert_eq!(
        saved_body.get("model").and_then(Value::as_str),
        Some("manual-org-model")
    );
    assert!(!has_property(&saved_body, "api_key"));

    flow.key_field.clear();
    let tested = flow.test_connection(&fetched);
    let Some(test_body) = tested else {
        assert!(false, "test connection should run with a stored key");
        return;
    };
    assert_eq!(flow.test_calls.len(), 1);
    assert_eq!(
        test_body.get("endpoint").and_then(Value::as_str),
        Some("https://llm.internal.example/v1/chat/completions")
    );
    assert_eq!(
        test_body.get("model").and_then(Value::as_str),
        Some("manual-org-model")
    );
    assert!(!has_property(&test_body, "api_key"));
    assert!(
        flow.message
            .as_deref()
            .unwrap_or("")
            .contains("Reachable, latency 42 ms"),
        "test connection reports success: {:?}",
        flow.message
    );
    assert!(flow.models_calls.len() >= 2, "test connection refreshes models");
}

#[test]
fn settings_keyless_org_and_saved_provider_auto_load_models() {
    let keyless_cfg = Config {
        mode: "own_key".to_string(),
        endpoint: "http://192.168.50.10:8000/v1/chat/completions".to_string(),
        endpoint_host: "192.168.50.10".to_string(),
        model: String::new(),
        has_key: false,
        has_account_key: false,
    };
    let keyless_fetched = vec![
        "local-model-one".to_string(),
        "local-model-two".to_string(),
    ];
    let keyless = ProviderFlow::open(keyless_cfg, &keyless_fetched, 1);
    assert_eq!(keyless.url, "http://192.168.50.10:8000/v1/chat/completions");
    assert!(keyless.models_calls.iter().any(|request| {
        request.get("id").and_then(Value::as_str) == Some("org")
            && request.get("url").and_then(Value::as_str)
                == Some("http://192.168.50.10:8000/v1/chat/completions")
    }));
    assert_eq!(keyless.selected, "local-model-one");
    assert!(keyless.options.iter().any(|item| item == "__other"));

    let provider_cfg = Config {
        mode: "own_key".to_string(),
        endpoint: "https://api.openai.com/v1/chat/completions".to_string(),
        endpoint_host: "api.openai.com".to_string(),
        model: "custom-saved-model".to_string(),
        has_key: true,
        has_account_key: false,
    };
    let provider_fetched = vec!["gpt-5-mini".to_string(), "gpt-5.6-sol".to_string()];
    let mut provider = ProviderFlow::open(provider_cfg, &provider_fetched, 9);
    assert_eq!(provider.provider_id, "openai");
    assert!(provider.options.iter().any(|item| item == "custom-saved-model"));
    assert!(provider.options.iter().any(|item| item == "gpt-5-mini"));
    assert_eq!(provider.selected, "custom-saved-model");
    assert!(provider.models_calls.iter().any(|request| {
        request.get("id").and_then(Value::as_str) == Some("openai")
            && request.get("url").and_then(Value::as_str)
                == Some("https://api.openai.com/v1/chat/completions")
            && !has_property(request, "api_key")
    }));
    provider.key_field.clear();
    let tested = provider.test_connection(&provider_fetched);
    let Some(body) = tested else {
        assert!(false, "stored provider key should allow testing without re-typing");
        return;
    };
    assert_eq!(provider.test_calls.len(), 1);
    assert_eq!(
        body.get("endpoint").and_then(Value::as_str),
        Some("https://api.openai.com/v1/chat/completions")
    );
    assert_eq!(
        body.get("model").and_then(Value::as_str),
        Some("custom-saved-model")
    );
    assert!(!has_property(&body, "api_key"));
}
