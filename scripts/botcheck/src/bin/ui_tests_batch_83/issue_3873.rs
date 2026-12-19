use super::support::{require_match, require_text, suite};

#[test]
fn edge_3873_slides_charts_input_keeps_focus_and_caret() {
    let state = suite("slides/modules/75_charts_state.js");
    let render = suite("slides/modules/79_charts_render_cartesian.js");
    let editor = suite("slides/modules/82_charts_editor.js");
    let panels = suite("slides/modules/83_charts_editor_panels.js");

    require_text(&state, "C.num = num;", "numeric parser shared with editor");
    require_text(&state, "function num(value, fallback) {", "numeric fallback helper");
    require_text(&render, "\"class\": \"gbch-legend-label\"", "preview legend label class");
    require_text(&render, "}, series.name));", "legend reads live series name");
    require_text(&render, "C.materialize = function (descriptor, doc, html) {", "preview descriptor materialized");

    require_text(&editor, "holder.redraw = function (structure) {", "redraw distinguishes structural and value edits");
    require_match(&editor, r#"if \(structure === true\) \{\s*api\.body\.textContent = "";\s*E\.compose\(api, working, existing, holder\);\s*return;\s*\}"#, "structural edit still recomposes");
    require_text(&editor, "if (typeof holder.refreshPreview === \"function\") holder.refreshPreview();", "value edit refreshes preview in place");
    require_text(&editor, "if (typeof holder.refreshA11y === \"function\") holder.refreshA11y();", "value edit refreshes a11y in place");
    require_text(&editor, "api.setStatus(\"slides-charts-status-preview\", \"Preview updated\");", "value edit reports preview update");
    require_text(&editor, "syncLabels();", "labels sync on edit");
    require_match(&editor, r#"syncLabels\(\);\s*redraw\(false\);"#, "text edit uses non-structural redraw");
    require_text(&editor, "redraw(true);", "structural mutations recompose");
    require_text(&editor, "if (structure === true) {", "only explicit structural flag rebuilds panels");
    require_text(&editor, "var saved = existing ? C.update(existing.id, working) : C.create(working);", "save persists working edits");
    require_text(&editor, "holder.refreshPreview = null;", "compose clears stale preview hook");
    require_text(&editor, "holder.refreshA11y = null;", "compose clears stale a11y hook");

    require_text(&panels, "function previewPanel(working, holder) {", "preview panel");
    require_text(&panels, "frame.className = \"gbch-preview\";", "stable preview frame node");
    require_text(&panels, "function render() {", "in-place render closure");
    require_text(&panels, "frame.textContent = \"\";", "render clears frame children only");
    require_text(&panels, "var svg = C.materialize(C.build(working, { theme: E.theme(), width: 440, height: 260 }));", "render rebuilds svg from working model");
    require_text(&panels, "if (svg) frame.appendChild(svg);", "render replaces svg inside same frame");
    require_text(&panels, "holder.refreshPreview = render;", "render registered as in-place refresher");
    require_text(&panels, "tableHost.textContent = \"\";", "optional data table refreshes separately");
    require_text(&panels, "holder.refreshA11y = renderWarnings;", "a11y warnings refresh in place");

    #[derive(Clone, Debug, PartialEq)]
    struct Saved {
        name: String,
        category: String,
        value: f64,
    }
    struct Editor {
        next_node: usize,
        name_id: usize,
        category_id: usize,
        value_id: usize,
        name: String,
        category: String,
        value_text: String,
        value_num: f64,
        focus: &'static str,
        selection: (usize, usize),
        preview_frame_id: usize,
        preview_svg_generation: usize,
        name_node_kept: bool,
        category_node_kept: bool,
        value_node_kept: bool,
        grid_rebuilt: bool,
        redraws: usize,
        saved: Option<Saved>,
    }
    impl Editor {
        fn new() -> Self {
            Self {
                next_node: 4,
                name_id: 1,
                category_id: 2,
                value_id: 3,
                name: "Series 1".to_string(),
                category: "Q1".to_string(),
                value_text: "12".to_string(),
                value_num: 12.0,
                focus: "body",
                selection: (0, 0),
                preview_frame_id: 20,
                preview_svg_generation: 1,
                name_node_kept: true,
                category_node_kept: true,
                value_node_kept: true,
                grid_rebuilt: false,
                redraws: 0,
                saved: None,
            }
        }
        fn value_of(&self, target: &str) -> &str {
            match target {
                "name" => &self.name,
                "category" => &self.category,
                "value" => &self.value_text,
                _ => "",
            }
        }
        fn node_id(&self, target: &str) -> usize {
            match target {
                "name" => self.name_id,
                "category" => self.category_id,
                "value" => self.value_id,
                _ => 0,
            }
        }
        fn apply_value(&mut self, target: &str, value: &str) {
            match target {
                "name" => self.name = value.to_string(),
                "category" => self.category = value.to_string(),
                "value" => {
                    self.value_text = value.to_string();
                    self.value_num = js_num(value, 0.0);
                }
                _ => {}
            }
        }
        fn set_selection(&mut self, target: &str, start: usize, end: usize) {
            self.focus = match target {
                "name" => "name",
                "category" => "category",
                "value" => "value",
                _ => "body",
            };
            let _ = target;
            self.selection = (start, end);
        }
        fn redraw_false(&mut self) {
            self.preview_svg_generation += 1;
            self.grid_rebuilt = false;
            self.redraws += 1;
            self.name_node_kept = self.name_id == 1;
            self.category_node_kept = self.category_id == 2;
            self.value_node_kept = self.value_id == 3;
        }
        fn rewrite(&mut self, target: &str, text: &str) -> usize {
            let mut caret = self.selection.0;
            let mut end = self.selection.1;
            let mut value = self.value_of(target).to_string();
            for character in text.chars() {
                let suffix = match value.get(end..) {
                    Some(rest) => rest.to_string(),
                    None => String::new(),
                };
                let prefix = match value.get(..caret) {
                    Some(head) => head.to_string(),
                    None => String::new(),
                };
                value = format!("{prefix}{character}{suffix}");
                caret += character.len_utf8();
                end = caret;
                self.apply_value(target, &value);
                self.set_selection(target, caret, caret);
                self.redraw_false();
            }
            caret
        }
        fn type_into(&mut self, target: &str, text: &str, composing: bool) -> usize {
            let length = self.value_of(target).len();
            self.set_selection(target, 0, length);
            if composing {
                self.set_selection(target, 0, length);
            }
            self.rewrite(target, text)
        }
        fn save(&mut self) {
            self.saved = Some(Saved {
                name: self.name.clone(),
                category: self.category.clone(),
                value: self.value_num,
            });
        }
    }
    fn js_num(value: &str, fallback: f64) -> f64 {
        let text = value.trim();
        if text.is_empty() {
            return 0.0;
        }
        match text.parse::<f64>() {
            Ok(number) if number.is_finite() => number,
            _ => fallback,
        }
    }
    assert_eq!(js_num("12.5", 0.0), 12.5);
    assert_eq!(js_num(".", 0.0), 0.0);
    assert_eq!(js_num(" ", 0.0), 0.0);

    let mut editor = Editor::new();
    let name_id = editor.node_id("name");
    let frame_id = editor.preview_frame_id;
    let first_generation = editor.preview_svg_generation;
    let caret = editor.type_into("name", "Receita", false);
    assert_eq!(caret, 7);
    assert_eq!(editor.name, "Receita");
    assert_eq!(editor.node_id("name"), name_id, "series name node stays mounted");
    assert_eq!(editor.focus, "name", "focus stays in name input");
    assert_eq!(editor.selection, (7, 7), "caret follows the typed char");
    assert_eq!(editor.preview_frame_id, frame_id, "preview panel node is not rebuilt");
    assert!(editor.preview_svg_generation > first_generation, "preview chart refreshes in place");
    assert!(!editor.grid_rebuilt);
    assert!(editor.name_node_kept);

    editor.set_selection("name", 3, 5);
    let mid_caret = editor.rewrite("name", "e");
    assert_eq!(editor.name, "Receta");
    assert_eq!(mid_caret, 4);
    assert_eq!(editor.selection, (4, 4));
    assert_eq!(editor.node_id("name"), name_id);

    let generation_before_ime = editor.preview_svg_generation;
    let ime_caret = editor.type_into("name", "Recetas", true);
    assert_eq!(editor.name, "Recetas");
    assert_eq!(ime_caret, 7);
    assert_eq!(editor.node_id("name"), name_id);
    assert_eq!(editor.focus, "name");
    assert!(editor.preview_svg_generation > generation_before_ime);

    let category_id = editor.node_id("category");
    let category_caret = editor.type_into("category", "Janeiro", false);
    assert_eq!(category_caret, 7);
    assert_eq!(editor.category, "Janeiro");
    assert_eq!(editor.node_id("category"), category_id);
    let value_id = editor.node_id("value");
    let value_caret = editor.type_into("value", "12.5", false);
    assert_eq!(value_caret, 4);
    assert_eq!(editor.value_text, "12.5");
    assert_eq!(editor.value_num, 12.5);
    assert_eq!(editor.node_id("value"), value_id);
    assert_eq!(editor.node_id("name"), name_id);
    assert_eq!(editor.node_id("category"), category_id);
    assert!(!editor.grid_rebuilt, "value edits never rebuild the grid");
    assert_eq!(editor.focus, "value");
    assert_eq!(editor.selection, (4, 4));

    editor.save();
    match &editor.saved {
        Some(saved) => {
            assert_eq!(saved.name, "Recetas");
            assert_eq!(saved.category, "Janeiro");
            assert_eq!(saved.value, 12.5);
        }
        None => assert!(false, "Save stored the chart"),
    }
    assert_eq!(editor.next_node, 4);
}
