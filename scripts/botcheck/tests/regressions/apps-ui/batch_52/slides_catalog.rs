use serde_json::Value;

#[derive(Clone, Debug)]
pub(super) struct FetchCall {
    pub(super) url: String,
    pub(super) body: Value,
}

#[derive(Clone, Debug)]
pub(super) struct Toast {
    pub(super) kind: String,
}

#[derive(Clone, Debug)]
pub(super) struct Cache {
    pub(super) source: String,
    pub(super) src: String,
}

impl Cache {
    pub(super) fn source(&self) -> &str {
        &self.source
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub(super) id: &'static str,
    pub(super) kind: &'static str,
    pub(super) media_source: &'static str,
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) first_label_key: &'static str,
    pub(super) fields: Vec<(&'static str, &'static str)>,
}

fn image_fields() -> Vec<(&'static str, &'static str)> {
    vec![
        ("url", ""),
        ("drivePath", ""),
        ("file", ""),
        ("alt", ""),
        ("fit", "contain"),
    ]
}

pub(super) fn catalog_item(id: &str) -> Option<Item> {
    match id {
        "media-image" => Some(Item {
            id: "media-image",
            kind: "image",
            media_source: "url",
            width: 420.0,
            height: 260.0,
            first_label_key: "<slides-insert-url-label>",
            fields: image_fields(),
        }),
        "media-drive" => Some(Item {
            id: "media-drive",
            kind: "image",
            media_source: "drive",
            width: 420.0,
            height: 260.0,
            first_label_key: "<slides-insert-url-label>",
            fields: image_fields(),
        }),
        "media-upload" => Some(Item {
            id: "media-upload",
            kind: "image",
            media_source: "file",
            width: 420.0,
            height: 260.0,
            first_label_key: "<slides-insert-url-label>",
            fields: image_fields(),
        }),
        "media-video" => Some(Item {
            id: "media-video",
            kind: "video",
            media_source: "url",
            width: 480.0,
            height: 270.0,
            first_label_key: "<slides-insert-video-url-label>",
            fields: vec![("url", ""), ("alt", "")],
        }),
        _ => None,
    }
}

pub(super) struct PendingDrive {
    pub(super) generation: u64,
    pub(super) item_id: String,
}

pub(super) struct PendingRead {
    pub(super) generation: u64,
}
