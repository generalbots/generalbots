use super::support::{read, require_text, suite};

#[test]
fn edge_3754_sheet_sidebar_harness_contract_and_model() {
    let fixture = suite("tests/lib/sheet_sidebar_app.js");
    for token in [
        "createDocument",
        "const SUITE = path.resolve(__dirname, \"..\", \"..\")",
        "const BOOT = \"sheet/sheet-inline/02_boot.js\"",
        "function isReal(id)",
        "function bindSheet(target, sheetId, loadedSheet)",
        "beginSheetOpen: (inst, requestedId)",
        "isSheetOpenCurrent: (inst, token, requestedId)",
        "endSheetOpen: (inst, token)",
        "SheetAPI: { flush: () => Promise.resolve() }",
        "fetch = (url, options)",
        "/api/sheet/new",
        "/api/sheet/list",
        "/api/sheet/save",
        "/api/sheet/load",
        "01_sidebar_a.js",
        "01_sidebar_b.js",
        "app.boot = function (win)",
        "doc.currentScript = win.body",
        "app.respondDraft",
        "app.respondError",
        ".ss-metadata-card",
        "data-sheet-id",
        ".ss-card-name",
    ] {
        require_text(&fixture, token, "sheet sidebar harness");
    }

    let mini_dom = read("botui/tests/lib/mini_dom.js");
    for token in [
        "class MiniNode",
        "function createDocument",
        "querySelectorAll",
        "addEventListener",
        "dataset",
        "module.exports = { createDocument, MiniNode, parseSelector }",
    ] {
        require_text(&mini_dom, token, "mini DOM");
    }

    let sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js");
    for token in [
        "function _sheetCatalogState(body)",
        "function _sheetIsRealWorkbookId(id)",
        "function _sheetSortWorkbooks(items)",
        "function _sheetNormalizeWorkbooks(items)",
        "function _sheetMergePersistedWorkbooks(state, items)",
        "function _sheetUpsertWorkbookCard(ctx, item, previousId)",
        "function _sheetRemoveWorkbookCard(ctx, id)",
        "fetch('/api/sheet/new')",
        "fetch('/api/sheet/list')",
        "state.listSeq !== seq",
        "state.persisted",
        "__savedAtSeq",
        "ss-sidebar-header",
        "ss-metadata-card",
        "ss-card-name",
        "data-sheet-id",
        "sheet-my-sheets",
        "sheet-none",
        "sheet-sidebar-load-error",
    ] {
        require_text(&sidebar_a, token, "sidebar module A");
    }

    let sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js");
    for token in [
        "async function saveSheet(arg)",
        "fetch('/api/sheet/save'",
        "method: 'POST'",
        "stillOpen",
        "_sheetUpsertWorkbookCard",
        "_sheetIsRealWorkbookId(savedId)",
        "id !== savedId ? id : null",
        "j.fidelity === \"not_written\"",
        "worksheet_count",
    ] {
        require_text(&sidebar_b, token, "sidebar module B");
    }

    let boot = suite("sheet/sheet-inline/02_boot.js");
    for token in [
        "function startWindowOpen(options)",
        "loadingSheetId: 'current'",
        "fetch('/api/sheet/new'",
        "function stillScratch()",
        "D.boundSheetId(inst)",
        "D.isRealSheetId(bound)",
        "setState({ sheetId: draft.id, loadError: null, openState: 'loaded' })",
        "draftInput.dataset.modified",
        "loadFilesSidebar",
        "window.__SHEET_INITIAL_ID",
    ] {
        require_text(&boot, token, "sheet boot module");
    }

    let constants = suite("sheet/js/constants/01_constants.js");
    for token in [
        "function isRealSheetId(id)",
        "value !== \"\" && value !== \"current\" && value !== \"loading\"",
        "function boundSheetId(inst)",
        "function bindSheet(inst, sheetId, loadedSheet)",
        "if (!isRealSheetId(nextId) && isRealSheetId(currentId)) return false;",
        "function clearSheetBinding(inst)",
        "function beginSheetOpen(inst, requestedId)",
        "function isSheetOpenCurrent(inst, token, requestedId)",
        "function endSheetOpen(inst, token)",
        "D.isSheetOpenCurrent = isSheetOpenCurrent",
    ] {
        require_text(&constants, token, "sheet defaults constants");
    }
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "D.dirtyRevisions || (D.dirtyRevisions = new Map())", "dirty revisions map");
    require_text(&api, "D.SheetAPI = SheetAPI", "sheet API exposed");

    fn is_real(id: &str) -> bool {
        let value = id.trim();
        value != "" && value != "current" && value != "loading"
    }
    #[derive(Clone, Default)]
    struct Target {
        sheet_id: String,
        loaded_id: Option<String>,
        bind_epoch: u32,
    }
    impl Target {
        fn bound_id(&self) -> String {
            match &self.loaded_id {
                Some(id) if !id.is_empty() => id.clone(),
                _ => self.sheet_id.clone(),
            }
        }
        fn bind(&mut self, sheet_id: &str, loaded: Option<Option<&str>>) -> bool {
            let next = sheet_id.trim().to_string();
            let current = self.bound_id();
            if !is_real(&next) && is_real(&current) {
                return false;
            }
            self.sheet_id = next.clone();
            if let Some(value) = loaded {
                self.loaded_id = match value {
                    Some(id) if !id.is_empty() => Some(id.to_string()),
                    _ => None,
                };
            }
            if is_real(&next) {
                self.bind_epoch += 1;
            }
            true
        }
    }
    assert!(!is_real(""));
    assert!(!is_real("current"));
    assert!(!is_real(" loading "));
    assert!(is_real("draft-3754"));
    let mut target = Target::default();
    assert!(target.bind("current", None));
    assert_eq!(target.bound_id(), "current");
    // A stale sentinel save cannot overwrite a real workbook.
    assert!(target.bind("real-b", Some(Some("real-b"))));
    assert!(!target.bind("current", Some(Some("current"))));
    assert_eq!(target.sheet_id, "real-b");
    assert_eq!(target.bind_epoch, 1);
    assert!(target.bind("draft-3754", Some(Some("draft-3754"))));
    assert_eq!(target.sheet_id, "draft-3754");
    assert_eq!(target.bind_epoch, 2);
    let mut scratch = Target::default();
    scratch.sheet_id = "current".to_string();
    assert!(!scratch.bind("loading", None));
    assert_eq!(scratch.sheet_id, "current");

    #[derive(Default)]
    struct OpenToken {
        seq: u32,
        pending: bool,
        target: String,
    }
    impl OpenToken {
        fn begin(&mut self, requested: &str) -> u32 {
            self.seq += 1;
            self.pending = true;
            self.target = requested.trim().to_string();
            self.seq
        }
        fn current(&self, token: u32, requested: Option<&str>) -> bool {
            if token == 0 {
                return true;
            }
            if self.seq != token || !self.pending {
                return false;
            }
            match requested {
                Some(id) => self.target.trim() == id.trim(),
                None => true,
            }
        }
        fn end(&mut self, token: u32) {
            if self.seq == token {
                self.pending = false;
                self.target.clear();
            }
        }
    }
    let mut open = OpenToken::default();
    let first = open.begin("current");
    assert!(open.current(first, Some("current")));
    let second = open.begin("real-b");
    assert!(!open.current(first, Some("current")));
    assert!(open.current(second, Some("real-b")));
    assert!(!open.current(second, Some("current")));
    open.end(first);
    assert!(open.current(second, Some("real-b")));
    open.end(second);
    assert!(!open.current(second, Some("real-b")));

    #[derive(Clone, Debug, PartialEq)]
    struct Work {
        id: String,
        name: String,
        updated: u64,
        worksheet_count: u32,
    }
    fn normalize(items: Vec<Work>) -> Vec<Work> {
        let mut out: Vec<Work> = Vec::new();
        for item in items {
            if !is_real(&item.id) {
                continue;
            }
            match out.iter().position(|entry| entry.id == item.id) {
                Some(at) => out[at] = item,
                None => out.push(item),
            }
        }
        out
    }
    fn sort(mut items: Vec<Work>) -> Vec<Work> {
        items.sort_by(|a, b| {
            b.updated
                .cmp(&a.updated)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        items
    }
    fn upsert(state: &mut Catalog, item: Work) -> bool {
        if !is_real(&item.id) {
            return false;
        }
        state.items = normalize(state.items.clone());
        match state
            .items
            .iter()
            .position(|entry| entry.id == item.id)
        {
            Some(at) => state.items[at] = item.clone(),
            None => state.items.push(item.clone()),
        }
        state.list_seq += 1;
        state.persisted = Some((item, state.list_seq));
        state.items = sort(state.items.clone());
        true
    }
    #[derive(Default)]
    struct Catalog {
        items: Vec<Work>,
        list_seq: u32,
        persisted: Option<(Work, u32)>,
    }
    impl Catalog {
        fn request(&mut self) -> u32 {
            self.list_seq += 1;
            self.list_seq
        }
        fn apply(&mut self, seq: u32, items: Vec<Work>) {
            if seq != self.list_seq {
                return;
            }
            let mut merged = normalize(items);
            if let Some((saved, saved_seq)) = self.persisted.clone() {
                if self.list_seq.saturating_sub(saved_seq) <= 1 && is_real(&saved.id) {
                    match merged.iter().position(|entry| entry.id == saved.id) {
                        None => merged.push(saved),
                        Some(at) => {
                            if saved.updated >= merged[at].updated {
                                merged[at] = saved;
                            }
                        }
                    }
                }
                self.persisted = None;
            }
            self.items = sort(merged);
        }
    }
    let mut catalog = Catalog::default();
    assert!(upsert(
        &mut catalog,
        Work {
            id: "draft-3754".to_string(),
            name: "Synthetic 3754".to_string(),
            updated: 20,
            worksheet_count: 1,
        }
    ));
    let seq = catalog.request();
    catalog.apply(
        seq,
        vec![Work {
            id: "old-a".to_string(),
            name: "Budget".to_string(),
            updated: 10,
            worksheet_count: 1,
        }],
    );
    assert_eq!(catalog.items[0].id, "draft-3754");
    assert_eq!(catalog.items.len(), 2);
    let seq = catalog.request();
    catalog.apply(
        seq,
        vec![
            Work {
                id: "old-a".to_string(),
                name: "Budget".to_string(),
                updated: 10,
                worksheet_count: 1,
            },
            Work {
                id: "current".to_string(),
                name: "Ghost".to_string(),
                updated: 99,
                worksheet_count: 1,
            },
            Work {
                id: "draft-3754".to_string(),
                name: "Synthetic 3754".to_string(),
                updated: 20,
                worksheet_count: 1,
            },
        ],
    );
    assert_eq!(catalog.items[0].id, "draft-3754");
    assert_eq!(catalog.items.len(), 2);
    assert!(!catalog.items.iter().any(|item| item.id == "current"));
    let stale = catalog.request();
    let saved_seq = catalog.list_seq;
    assert!(saved_seq >= stale);
    assert!(upsert(
        &mut catalog,
        Work {
            id: "draft-3754".to_string(),
            name: "Synthetic 3754".to_string(),
            updated: 30,
            worksheet_count: 1,
        }
    ));
    catalog.apply(
        stale,
        vec![Work {
            id: "old-a".to_string(),
            name: "Budget".to_string(),
            updated: 10,
            worksheet_count: 1,
        }],
    );
    assert_eq!(catalog.items[0].id, "draft-3754");
    assert_eq!(catalog.items.len(), 2);

    // Boot draft guard: a workbook opened while the draft is in flight wins.
    #[derive(Clone, PartialEq)]
    enum Boot {
        Scratch,
        Draft(String),
        Bound(String),
    }
    fn still_scratch(state: &Boot) -> bool {
        match state {
            Boot::Bound(id) => !is_real(id),
            _ => true,
        }
    }
    fn apply_draft(state: &mut Boot, id: &str) {
        if !still_scratch(state) {
            return;
        }
        *state = Boot::Draft(id.to_string());
    }
    let mut booted = Boot::Scratch;
    assert!(still_scratch(&booted));
    apply_draft(&mut booted, "draft-3754");
    assert_eq!(booted, Boot::Draft("draft-3754".to_string()));
    let mut raced = Boot::Scratch;
    raced = Boot::Bound("real-b".to_string());
    apply_draft(&mut raced, "draft-3754");
    assert_eq!(raced, Boot::Bound("real-b".to_string()));
    assert!(!still_scratch(&raced));
}
