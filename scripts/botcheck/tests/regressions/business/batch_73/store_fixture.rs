use super::store_model::{App, Command};
use std::collections::BTreeMap;

pub fn en_tasks() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert(
        "store-task-timezones".to_string(),
        "compare time zones, timezone converter, comparing time zones".to_string(),
    );
    map.insert(
        "store-task-stopwatch".to_string(),
        "time a lap, stopwatch, lap timer, timing a lap".to_string(),
    );
    map.insert(
        "store-task-translation".to_string(),
        "review a translation, translate text, reviewing a translation".to_string(),
    );
    map
}

pub fn pt_tasks() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert(
        "store-task-timezones".to_string(),
        "comparar fusos horários, conversor de fuso horário".to_string(),
    );
    map.insert(
        "store-task-stopwatch".to_string(),
        "cronometrar uma volta, cronômetro".to_string(),
    );
    map.insert(
        "store-task-translation".to_string(),
        "revisar uma tradução, traduzir texto".to_string(),
    );
    map
}

pub fn sample_catalog() -> Vec<App> {
    let receipts = App {
        id: "receipts",
        title: "Receipts",
        category: "office",
        description: "Keep purchase paperwork",
        keywords: "paper archive",
        url: "/suite/receipts/receipts.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: Some("drive"),
        commands: vec![
            Command {
                name: "receipts.find",
                label: "Find receipt",
                summary: "Locate a delivery note",
                derived: false,
                navigation: false,
                deep_link: None,
            },
            Command {
                name: "receipts.derived",
                label: "Delivery note endpoint",
                summary: "Find receipt API",
                derived: true,
                navigation: false,
                deep_link: None,
            },
        ],
    };
    let secret = App {
        id: "secret",
        title: "Secret tools",
        category: "office",
        description: "Nothing public",
        keywords: "misc",
        url: "/suite/secret/secret.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: None,
        commands: vec![Command {
            name: "secret.derived",
            label: "Find receipt",
            summary: "delivery note technical endpoint",
            derived: true,
            navigation: false,
            deep_link: None,
        }],
    };
    let clock = App {
        id: "clock",
        title: "Clock",
        category: "utilities",
        description: "Local time and date",
        keywords: "time stopwatch",
        url: "/suite/clock/clock.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: None,
        commands: Vec::new(),
    };
    let timer = App {
        id: "timer",
        title: "Timer",
        category: "utilities",
        description: "Countdown",
        keywords: "countdown",
        url: "/suite/timer/timer.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: None,
        commands: Vec::new(),
    };
    let translation = App {
        id: "translation",
        title: "Tradução",
        category: "office",
        description: "Translate text",
        keywords: "language",
        url: "/suite/translation/translation.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: None,
        commands: Vec::new(),
    };
    let opener = App {
        id: "opener",
        title: "Open Docs",
        category: "office",
        description: "Documents",
        keywords: "docs",
        url: "/suite/docs/docs.html",
        enabled: true,
        openable: true,
        open_blocker: "",
        requires: None,
        commands: vec![Command {
            name: "docs.open",
            label: "Open document",
            summary: "Open a document",
            derived: false,
            navigation: true,
            deep_link: Some("app://docs"),
        }],
    };
    let blocked = App {
        id: "blocked",
        title: "Blocked docs",
        category: "office",
        description: "Needs component",
        keywords: "docs",
        url: "/suite/docs/docs.html",
        enabled: true,
        openable: false,
        open_blocker: "missing_component",
        requires: None,
        commands: vec![Command {
            name: "blocked.open",
            label: "Open document",
            summary: "Open a document",
            derived: false,
            navigation: true,
            deep_link: Some("app://docs"),
        }],
    };
    vec![receipts, secret, clock, timer, translation, opener, blocked]
}
