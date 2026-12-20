use super::count_model::Translator;
use super::inspection_model::{create_draft, Draft};
use super::inspection_storage::{save_draft, MemoryStorage};
use super::inspection_report::{to_report, Report};

pub struct PanelRender {
    pub views: usize,
    pub stages: usize,
    pub mark_labels: usize,
    pub callout_numbers: usize,
}

pub struct PanelState {
    pub draft: Option<Draft>,
    pub storage: MemoryStorage,
    pub status: String,
    pub report_open: bool,
    pub mounted: bool,
    pub rendered: Option<PanelRender>,
}

impl PanelState {
    pub fn new(storage: MemoryStorage) -> Self {
        Self {
            draft: None,
            storage,
            status: String::new(),
            report_open: false,
            mounted: true,
            rendered: None,
        }
    }

    pub fn template(&self) -> String {
        r#"<section class="vision-inspection" id="visionInspection" aria-labelledby="visionInspectionHeading"><div class="vision-inspection-head"><h3 id="visionInspectionHeading" data-i18n="vision-inspect-title">Inspection</h3></div><div class="vision-inspection-body" id="visionInspectionBody" hidden><span class="vision-inspection-status" id="visionInspectionStatus" role="status" aria-live="polite"></span><div class="vision-inspection-sources" id="visionInspectionSources"></div></div></section>"#.to_string()
    }

    pub fn start(&mut self) {
        let draft = create_draft("insp-panel", "", None);
        self.draft = Some(draft);
        self.report_open = false;
        self.persist();
        self.refresh();
    }

    pub fn persist(&mut self) {
        let draft = match self.draft.as_ref() {
            Some(value) => value.clone(),
            None => return,
        };
        let saved = save_draft(&mut self.storage, &draft);
        self.status = if saved.ok {
            "Draft saved in this browser".to_string()
        } else {
            "Could not save the draft in this browser".to_string()
        };
    }

    pub fn draft_mut(&mut self) -> Option<&mut Draft> {
        self.draft.as_mut()
    }

    pub fn refresh(&mut self) {
        let draft = match self.draft.as_ref() {
            Some(value) => value,
            None => {
                self.rendered = None;
                return;
            }
        };
        let views = draft.sources.len();
        let marks = draft.marks.len();
        self.rendered = Some(PanelRender {
            views,
            stages: views,
            mark_labels: marks,
            callout_numbers: marks,
        });
    }

    pub fn report(&self, translator: &Translator) -> Option<Report> {
        self.draft
            .as_ref()
            .map(|draft| to_report(draft, translator))
    }
}
