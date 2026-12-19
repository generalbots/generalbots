//! Canonical XRM category taxonomy and legacy kind/contact_type mapping.

use crate::xrm_tools::value::{py_casefold, slug, py_str_or_empty};

pub const CANONICAL_CATEGORIES: [&str; 11] = [
    "investor_fund",
    "investor_angel",
    "accelerator",
    "partner",
    "customer",
    "media",
    "program",
    "platform",
    "lead",
    "vendor",
    "other",
];

pub fn is_canonical(category: &str) -> bool {
    CANONICAL_CATEGORIES.contains(&category)
}

fn alias(slug_value: &str) -> Option<&'static str> {
    let value = match slug_value {
        "fund" | "funds" | "fundo" | "fundos" | "vc" | "vcs" | "venture"
        | "ventures" | "venture_capital" | "venturecapital" | "private_equity"
        | "privateequity" | "investor_fund" => "investor_fund",
        "angel" | "angels" | "angel_investor" | "angelinvestor" | "business_angel"
        | "investor_angel" | "anjo" | "anjos" => "investor_angel",
        "accelerator" | "accelerators" | "acceleration" | "incubator" | "incubation" => {
            "accelerator"
        }
        "partner" | "partners" | "partnership" | "channel_partner" | "reseller" | "alliance" => {
            "partner"
        }
        "customer" | "customers" | "client" | "clients" | "cliente" | "clientes" | "buyer" => {
            "customer"
        }
        "media" | "press" | "journalist" | "journalism" | "news" | "imprensa" => "media",
        "program" | "programme" | "programs" | "programmes" | "cohort" | "programa" => "program",
        "platform" | "platforms" | "marketplace" | "plataforma" => "platform",
        "lead" | "leads" | "prospect" | "prospects" | "opportunity" | "oportunidade" => "lead",
        "vendor" | "vendors" | "supplier" | "suppliers" | "provider" | "fornecedor" => "vendor",
        "other" | "others" | "misc" | "miscellaneous" | "unknown" | "outro" => "other",
        _ => return None,
    };
    Some(value)
}

fn is_investor_kind(value: &str) -> bool {
    matches!(
        value,
        "investor" | "investors" | "investment" | "investimento" | "investimentos"
    )
}

fn is_fund_type(value: &str) -> bool {
    matches!(
        value,
        "fund"
            | "funds"
            | "fundo"
            | "fundos"
            | "vc"
            | "vcs"
            | "venture"
            | "venture_capital"
            | "private_equity"
    )
}

fn is_angel_type(value: &str) -> bool {
    matches!(
        value,
        "angel" | "angels" | "anjo" | "anjos" | "business_angel" | "angel_investor"
    )
}

pub fn slug_value(value: &str) -> String {
    let mut prepared = py_casefold(&value.to_string());
    prepared = prepared.replace('&', " and ");
    slug(&prepared)
}

pub fn normalize_name(name: &str) -> String {
    let text = py_casefold(&name.to_string()).replace('&', " and ");
    let decomposed = crate::xrm_tools::value::strip_accents(&text);
    let mut out = String::new();
    for ch in decomposed.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    let mut words: Vec<String> = Vec::new();
    for part in out.split_whitespace() {
        if !part.is_empty() {
            words.push(part.to_lowercase());
        }
    }
    words.join(" ")
}

pub fn identity_key(name: &str, category: &str) -> String {
    format!("{}|{}", normalize_name(name), slug_value(category))
}

pub fn map_category(kind: &str, contact_type: &str) -> String {
    let kind_slug = slug_value(kind);
    let type_slug = slug_value(contact_type);
    if kind_slug == "lead" {
        return "lead".to_string();
    }
    let type_category = alias(&type_slug);
    let kind_category = alias(&kind_slug);
    if is_investor_kind(&kind_slug) {
        if is_angel_type(&type_slug) {
            return "investor_angel".to_string();
        }
        if is_fund_type(&type_slug) {
            return "investor_fund".to_string();
        }
    }
    if let Some(value) = type_category {
        return value.to_string();
    }
    if let Some(value) = kind_category {
        return value.to_string();
    }
    "other".to_string()
}

pub fn py_str_category(value: &serde_json::Value) -> String {
    py_str_or_empty(value)
}
