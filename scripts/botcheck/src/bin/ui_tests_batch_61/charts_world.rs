use super::charts_core::{
    default_chart, format_number, translate, value_label, Active, Chart, DialogState, GridLayout,
    InputKind, InputState, Mount, Preview, Series, TranslateMode,
};
use std::collections::BTreeMap;

pub(crate) struct ChartsWorld {
    pub(crate) layer: bool,
    pub(crate) translate: TranslateMode,
    pub(crate) seen_keys: Vec<String>,
    pub(crate) charts: Vec<Chart>,
    pub(crate) dialog: Option<DialogState>,
    pub(crate) mount: Mount,
    pub(crate) layer_depth: usize,
    pub(crate) active: Active,
    pub(crate) next_node: usize,
    pub(crate) next_chart: usize,
    pub(crate) next_frame: usize,
    pub(crate) next_svg: usize,
}

impl ChartsWorld {
    pub fn new(layer: bool, translate: TranslateMode) -> Self {
        Self {
            layer,
            translate,
            seen_keys: Vec::new(),
            charts: Vec::new(),
            dialog: None,
            mount: Mount::None,
            layer_depth: 0,
            active: Active::None,
            next_node: 1,
            next_chart: 0,
            next_frame: 0,
            next_svg: 0,
        }
    }

    fn allocate_node(&mut self) -> usize {
        let id = self.next_node;
        self.next_node += 1;
        id
    }

    pub(crate) fn rebuild_ui(&mut self, dialog: &mut DialogState) -> Result<(), String> {
        dialog.inputs.clear();
        dialog.sections = 5;
        let working = dialog.working.clone();
        let mut series_inputs = Vec::new();
        for index in 0..working.series.len() {
            let input_id = self.allocate_node();
            let label = translate(
                self.translate,
                &mut self.seen_keys,
                "slides-charts-series-name-n",
                "Series { $n } name",
                &[("n", (index + 1).to_string())],
            );
            dialog.inputs.insert(
                input_id,
                InputState {
                    value: working.series[index].name.clone(),
                    selection_start: 0,
                    selection_end: 0,
                    mounted: true,
                    aria_label: label,
                    kind: InputKind::SeriesName(index),
                },
            );
            let remove_id = self.allocate_node();
            series_inputs.push((input_id, remove_id));
        }
        let mut category_inputs = Vec::new();
        for index in 0..working.categories.len() {
            let input_id = self.allocate_node();
            let label = translate(
                self.translate,
                &mut self.seen_keys,
                "slides-charts-category-n",
                "Category { $n }",
                &[("n", (index + 1).to_string())],
            );
            dialog.inputs.insert(
                input_id,
                InputState {
                    value: working.categories[index].clone(),
                    selection_start: 0,
                    selection_end: 0,
                    mounted: true,
                    aria_label: label,
                    kind: InputKind::CategoryName(index),
                },
            );
            category_inputs.push(input_id);
        }
        let mut value_inputs = Vec::new();
        for row in 0..working.categories.len() {
            let mut row_ids = Vec::new();
            for series_index in 0..working.series.len() {
                let input_id = self.allocate_node();
                let label = value_label(self.translate, &mut self.seen_keys, &working, row, series_index);
                let value = match working.series[series_index].values.get(row) {
                    Some(number) => format_number(*number),
                    None => "0".to_string(),
                };
                dialog.inputs.insert(
                    input_id,
                    InputState {
                        value,
                        selection_start: 0,
                        selection_end: 0,
                        mounted: true,
                        aria_label: label,
                        kind: InputKind::Value(row, series_index),
                    },
                );
                row_ids.push(input_id);
            }
            value_inputs.push(row_ids);
        }
        dialog.grid = GridLayout {
            series_inputs,
            category_inputs,
            value_inputs,
        };
        self.next_frame += 1;
        self.next_svg += 1;
        dialog.frame = Preview {
            frame_id: self.next_frame,
            svg_id: self.next_svg,
            legend: working.series.iter().map(|series| series.name.clone()).collect(),
        };
        dialog.footer_keys = vec![
            "slides-charts-save".to_string(),
            "slides-charts-close".to_string(),
        ];
        Ok(())
    }

    pub fn open_editor(&mut self, chart_id: Option<&str>, slide_index: f64) -> Result<(), String> {
        if self.dialog.is_some() {
            return Err("chart dialog already open".to_string());
        }
        let existing = match chart_id {
            Some(id) => self.charts.iter().find(|chart| chart.id == id).cloned(),
            None => None,
        };
        let working = match &existing {
            Some(chart) => chart.clone(),
            None => default_chart(slide_index),
        };
        let existing_id = existing.map(|chart| chart.id);
        let mut dialog = DialogState {
            grid: GridLayout {
                series_inputs: Vec::new(),
                category_inputs: Vec::new(),
                value_inputs: Vec::new(),
            },
            inputs: BTreeMap::new(),
            sections: 0,
            frame: Preview {
                frame_id: 0,
                svg_id: 0,
                legend: Vec::new(),
            },
            working,
            existing_id,
            footer_keys: Vec::new(),
        };
        self.rebuild_ui(&mut dialog)?;
        self.dialog = Some(dialog);
        self.mount = if self.layer { Mount::Host } else { Mount::Body };
        self.layer_depth = if self.layer { 1 } else { 0 };
        self.active = Active::Trigger;
        Ok(())
    }

    pub(crate) fn dialog_ref(&self) -> Result<&DialogState, String> {
        match &self.dialog {
            Some(dialog) => Ok(dialog),
            None => Err("chart dialog is closed".to_string()),
        }
    }

    pub(crate) fn dialog_mut(&mut self) -> Result<&mut DialogState, String> {
        match self.dialog.as_mut() {
            Some(dialog) => Ok(dialog),
            None => Err("chart dialog is closed".to_string()),
        }
    }

    pub(crate) fn take_dialog(&mut self) -> Result<DialogState, String> {
        match self.dialog.take() {
            Some(dialog) => Ok(dialog),
            None => Err("chart dialog is closed".to_string()),
        }
    }

    pub(crate) fn input_ref(&self, id: usize) -> Result<&InputState, String> {
        let dialog = self.dialog_ref()?;
        match dialog.inputs.get(&id) {
            Some(input) => Ok(input),
            None => Err(format!("input {id} missing")),
        }
    }

    pub fn name_input_id(&self, index: usize) -> Result<usize, String> {
        let dialog = self.dialog_ref()?;
        match dialog.grid.series_inputs.get(index) {
            Some((id, _)) => Ok(*id),
            None => Err(format!("series input {index} missing")),
        }
    }

    pub fn remove_button_id(&self, index: usize) -> Result<usize, String> {
        let dialog = self.dialog_ref()?;
        match dialog.grid.series_inputs.get(index) {
            Some((_, id)) => Ok(*id),
            None => Err(format!("remove button {index} missing")),
        }
    }

    pub fn category_input_id(&self, row: usize) -> Result<usize, String> {
        let dialog = self.dialog_ref()?;
        match dialog.grid.category_inputs.get(row) {
            Some(id) => Ok(*id),
            None => Err(format!("category input {row} missing")),
        }
    }

    pub fn value_input_id(&self, row: usize, series_index: usize) -> Result<usize, String> {
        let dialog = self.dialog_ref()?;
        let row_ids = match dialog.grid.value_inputs.get(row) {
            Some(ids) => ids,
            None => return Err(format!("value row {row} missing")),
        };
        match row_ids.get(series_index) {
            Some(id) => Ok(*id),
            None => Err(format!("value input {row},{series_index} missing")),
        }
    }

    pub fn input_value(&self, id: usize) -> Result<String, String> {
        Ok(self.input_ref(id)?.value.clone())
    }

    pub fn input_aria(&self, id: usize) -> Result<String, String> {
        Ok(self.input_ref(id)?.aria_label.clone())
    }

    pub fn input_selection(&self, id: usize) -> Result<(usize, usize), String> {
        let input = self.input_ref(id)?;
        Ok((input.selection_start, input.selection_end))
    }

    pub fn active_is_trigger(&self) -> bool {
        self.active == Active::Trigger
    }

    pub fn input_mounted(&self, id: usize) -> Result<bool, String> {
        Ok(self.input_ref(id)?.mounted)
    }

    pub fn save(&mut self) -> Result<Chart, String> {
        let mut dialog = self.take_dialog()?;
        let saved = if let Some(existing_id) = dialog.existing_id.clone() {
            let mut chart = dialog.working.clone();
            chart.id = existing_id.clone();
            if let Some(slot) = self.charts.iter_mut().find(|item| item.id == existing_id) {
                *slot = chart.clone();
            }
            chart
        } else {
            self.next_chart += 1;
            let mut chart = dialog.working.clone();
            chart.id = format!("chart_{}", self.next_chart);
            self.charts.push(chart.clone());
            dialog.existing_id = Some(chart.id.clone());
            dialog.working.id = chart.id.clone();
            chart
        };
        self.dialog = Some(dialog);
        Ok(saved)
    }

    pub fn click_footer(&mut self, key: &str) -> Result<(), String> {
        let has = {
            let dialog = self.dialog_ref()?;
            dialog.footer_keys.iter().any(|item| item == key)
        };
        if !has {
            return Err(format!("footer button {key} missing"));
        }
        if key == "slides-charts-close" {
            self.close_dialog()
        } else if key == "slides-charts-save" {
            self.save().map(|_| ())
        } else {
            Err(format!("unknown footer button {key}"))
        }
    }

    pub fn click_header_close(&mut self) -> Result<(), String> {
        self.close_dialog()
    }

    pub fn press_escape(&mut self) -> Result<(), String> {
        if self.dialog.is_none() {
            return Ok(());
        }
        self.close_dialog()
    }

    pub fn close_dialog(&mut self) -> Result<(), String> {
        self.dialog_ref()?;
        self.dialog = None;
        self.mount = Mount::None;
        self.layer_depth = 0;
        self.active = Active::Trigger;
        Ok(())
    }

    pub fn list(&self) -> Vec<Chart> {
        self.charts.clone()
    }

    pub fn last_saved(&self) -> Result<Chart, String> {
        match self.charts.last() {
            Some(chart) => Ok(chart.clone()),
            None => Err("no saved chart".to_string()),
        }
    }

    pub fn seen_keys(&self) -> Vec<String> {
        self.seen_keys.clone()
    }

    pub fn overlay_parent(&self) -> Mount {
        self.mount
    }

    pub fn layer_depth(&self) -> usize {
        self.layer_depth
    }

    pub fn sections(&self) -> Result<usize, String> {
        Ok(self.dialog_ref()?.sections)
    }

    pub fn rows_count(&self) -> Result<usize, String> {
        Ok(self.dialog_ref()?.working.categories.len() + 1)
    }

    pub fn header_cells(&self) -> Result<usize, String> {
        Ok(self.dialog_ref()?.working.series.len() + 1)
    }

    pub fn body_row_children(&self, row: usize) -> Result<usize, String> {
        let dialog = self.dialog_ref()?;
        if row >= dialog.working.categories.len() {
            return Err(format!("body row {row} missing"));
        }
        Ok(dialog.working.series.len() + 1)
    }

    pub fn grid_template(&self) -> Result<String, String> {
        let dialog = self.dialog_ref()?;
        Ok(format!(
            "repeat({}, minmax(var(--gbch-track-min, 132px), 1fr))",
            dialog.working.series.len() + 1
        ))
    }

    pub fn grid_cols(&self) -> Result<String, String> {
        let dialog = self.dialog_ref()?;
        Ok((dialog.working.series.len() + 1).to_string())
    }

    pub fn frame_id(&self) -> Result<usize, String> {
        Ok(self.dialog_ref()?.frame.frame_id)
    }

    pub fn svg_id(&self) -> Result<usize, String> {
        Ok(self.dialog_ref()?.frame.svg_id)
    }

    pub fn legend_labels(&self) -> Result<Vec<String>, String> {
        Ok(self.dialog_ref()?.frame.legend.clone())
    }

    pub fn has_title_control(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn has_chart_type_select(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn has_preview(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn has_header_close(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn footer_has(&self, key: &str) -> Result<bool, String> {
        let dialog = self.dialog_ref()?;
        Ok(dialog.footer_keys.iter().any(|item| item == key))
    }
}
