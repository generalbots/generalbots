//! Shared metric structs for the Rust port of webtest-ui-intake/10_scan.js.

#[derive(Default)]
pub struct DriveMetric {
    pub file_inputs: usize,
    pub ids: Vec<String>,
    pub with_accept: usize,
    pub with_capture: usize,
    pub with_webkitdirectory: usize,
    pub with_standard_directory: usize,
    pub file_accept_entries: usize,
    pub camera_accept: Option<String>,
    pub camera_capture: Option<String>,
    pub camera_on_general_input: bool,
    pub folder_bare_attribute: bool,
    pub lines: Vec<String>,
}

#[derive(Default)]
pub struct ButtonsMetric {
    pub upload: Vec<String>,
    pub camera: Vec<String>,
    pub folder: Vec<String>,
    pub folder_note: bool,
}

#[derive(Default)]
pub struct EventsMetric {
    pub supports_folder_probe: bool,
    pub hide_none_count: usize,
    pub folder_block_hide_count: usize,
    pub folder_note_revealed: bool,
    pub camera_click_bindings: usize,
    pub camera_input_binding: bool,
    pub folder_click_bindings: usize,
    pub explainer_flag: String,
    pub explainer_uses_modal: bool,
    pub get_user_media: bool,
}

#[derive(Default)]
pub struct ManifestMetric {
    pub exists: bool,
    pub name: String,
    pub has_share_target: bool,
    pub share_target_line: usize,
    pub action: String,
    pub method: String,
    pub enctype: String,
    pub files_param_name: String,
    pub accept_types: usize,
    pub title_text_url: bool,
    pub has_file_handlers: bool,
    pub has_shortcuts: bool,
}

#[derive(Default)]
pub struct ServiceWorkerMetric {
    pub exists: bool,
    pub intercept_share_post: bool,
    pub share_intercept_line: usize,
    pub shell_cache: String,
    pub share_cache: String,
    pub deletes_other_caches: bool,
    pub preserves_share_cache: bool,
    pub shared_redirect: bool,
    pub stores_files_in_cache: bool,
}

#[derive(Default)]
pub struct SharePageMetric {
    pub exists: bool,
    pub role_status: bool,
    pub writes_to_drive: bool,
}

#[derive(Default)]
pub struct ShellMetric {
    pub manifest_linked: bool,
    pub service_worker_registered: bool,
}

#[derive(Default)]
pub struct ServerRoutesMetric {
    pub share_intake_mentions: usize,
}

#[derive(Default)]
pub struct ChatReferenceMetric {
    pub camera_capture: bool,
    pub camera_accept: bool,
}

#[derive(Default)]
pub struct I18nMetric {
    pub keys: Vec<&'static str>,
    pub locales: Vec<&'static str>,
    pub by_key: Vec<(&'static str, Vec<String>)>,
}

#[derive(Default)]
pub struct Metrics {
    pub drive: DriveMetric,
    pub buttons: ButtonsMetric,
    pub events: EventsMetric,
    pub manifest: ManifestMetric,
    pub service_worker: ServiceWorkerMetric,
    pub share_page: SharePageMetric,
    pub shell: ShellMetric,
    pub server_routes: ServerRoutesMetric,
    pub chat_reference: ChatReferenceMetric,
    pub i18n: I18nMetric,
}
