//! Shared default catalog fixture mirroring the offline harness.

use super::palette_rank::{App, Command};

pub fn default_catalog() -> Vec<App> {
    vec![
        App {
            id: "docs".into(),
            title: "Docs".into(),
            keywords: "writer document text".into(),
            description: "Office document editor".into(),
            commands: vec![
                Command {
                    name: "docs-new".into(),
                    label: "New document".into(),
                    summary: "Creates a blank document".into(),
                    deep_link: Some("docs?new=1".into()),
                    ..Command::default()
                },
                Command {
                    name: "docs-open".into(),
                    label: "Open document".into(),
                    summary: "Opens a document by id".into(),
                    deep_link: Some("docs?id={doc_id}".into()),
                    ..Command::default()
                },
                Command {
                    name: "docs-optional".into(),
                    label: "Scoped document".into(),
                    summary: "Opens with optional ref".into(),
                    deep_link: Some("docs?id={doc_id}&ref={record?}".into()),
                    ..Command::default()
                },
            ],
            ..App::default()
        },
        App {
            id: "slides".into(),
            title: "Slides".into(),
            keywords: "presentation deck".into(),
            description: "Office presentation editor".into(),
            commands: vec![Command {
                name: "slides-new".into(),
                label: "New deck".into(),
                summary: "Creates a blank deck".into(),
                deep_link: Some("slides?new=1".into()),
                ..Command::default()
            }],
            ..App::default()
        },
        App {
            id: "sheet".into(),
            title: "Sheet".into(),
            keywords: "spreadsheet cell".into(),
            description: "Office spreadsheet editor".into(),
            commands: vec![Command {
                name: "sheet-api".into(),
                label: "Recalculate".into(),
                summary: "Recalculates formulas".into(),
                method: Some("POST".into()),
                path: Some("/api/sheet/recalculate".into()),
                ..Command::default()
            }],
            ..App::default()
        },
        App {
            id: "drive".into(),
            title: "Drive".into(),
            keywords: "file storage workspace".into(),
            description: "File storage workspace".into(),
            commands: Vec::new(),
            ..App::default()
        },
        App {
            id: "vibe-extra".into(),
            title: "Vibe tool".into(),
            toolwindow: true,
            ..App::default()
        },
    ]
}
