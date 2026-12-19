use super::charts_core::{parse_num, sync_labels, translate, Active, InputKind, Series, Step, TypeReport};
use super::charts_world::ChartsWorld;

impl ChartsWorld {


    pub fn focus_input(&mut self, id: usize) -> Result<(), String> {
        if !self.input_ref(id)?.mounted {
            return Err(format!("input {id} is detached"));
        }
        self.active = Active::Input(id);
        Ok(())
    }

    pub fn focus_body(&mut self) {
        self.active = Active::Body;
    }

    pub fn active_is_input(&self, id: usize) -> bool {
        self.active == Active::Input(id)
    }

    pub fn set_selection(&mut self, id: usize, start: usize, end: usize) -> Result<(), String> {
        let dialog = self.dialog_mut()?;
        match dialog.inputs.get_mut(&id) {
            Some(input) => {
                input.selection_start = start;
                input.selection_end = end;
                Ok(())
            }
            None => Err(format!("input {id} missing")),
        }
    }

    pub fn fire_input(&mut self, id: usize, value: &str) -> Result<(), String> {
        let mut dialog = self.take_dialog()?;
        let kind = match dialog.inputs.get(&id) {
            Some(input) if input.mounted => input.kind.clone(),
            Some(_) => {
                self.dialog = Some(dialog);
                return Err(format!("input {id} detached"));
            }
            None => {
                self.dialog = Some(dialog);
                return Err(format!("input {id} missing"));
            }
        };
        if let Some(input) = dialog.inputs.get_mut(&id) {
            input.value = value.to_string();
        }
        match kind {
            InputKind::SeriesName(index) => {
                if let Some(series) = dialog.working.series.get_mut(index) {
                    series.name = value.to_string();
                }
            }
            InputKind::CategoryName(index) => {
                if let Some(category) = dialog.working.categories.get_mut(index) {
                    *category = value.to_string();
                }
            }
            InputKind::Value(row, series_index) => {
                let number = parse_num(value);
                if let Some(series) = dialog.working.series.get_mut(series_index) {
                    if let Some(slot) = series.values.get_mut(row) {
                        *slot = number;
                    }
                }
            }
        }
        sync_labels(self.translate, &mut self.seen_keys, &mut dialog);
        self.next_svg += 1;
        dialog.frame.svg_id = self.next_svg;
        dialog.frame.legend = dialog
            .working
            .series
            .iter()
            .map(|series| series.name.clone())
            .collect();
        self.dialog = Some(dialog);
        Ok(())
    }

    pub fn composition_event(&mut self, id: usize, _name: &str) -> Result<(), String> {
        self.input_ref(id)?;
        Ok(())
    }

    pub fn rewrite_selection(&mut self, id: usize, text: &str) -> Result<Vec<Step>, String> {
        self.focus_input(id)?;
        let (mut caret, mut end) = self.input_selection(id)?;
        let mut steps = Vec::new();
        for ch in text.chars() {
            let current = self.input_ref(id)?.value.clone();
            let chars: Vec<char> = current.chars().collect();
            let start = caret.min(chars.len());
            let stop = end.max(start).min(chars.len());
            let mut next: String = chars[..start].iter().collect();
            next.push(ch);
            next.extend(chars[stop..].iter());
            caret = start + 1;
            end = caret;
            {
                let dialog = self.dialog_mut()?;
                if let Some(input) = dialog.inputs.get_mut(&id) {
                    input.selection_start = caret;
                    input.selection_end = caret;
                }
            }
            self.fire_input(id, &next)?;
            let focus_ok = self.active == Active::Input(id);
            let input = self.input_ref(id)?;
            let mounted_ok = input.mounted;
            let caret_ok = input.selection_start == caret && input.selection_end == caret;
            steps.push(Step {
                ch,
                focus_ok,
                mounted_ok,
                caret_ok,
                selection_start: input.selection_start,
                selection_end: input.selection_end,
                caret,
            });
        }
        Ok(steps)
    }

    pub fn type_into(&mut self, id: usize, text: &str) -> Result<TypeReport, String> {
        let length = self.input_ref(id)?.value.chars().count();
        self.set_selection(id, 0, length)?;
        let steps = self.rewrite_selection(id, text)?;
        let value = self.input_value(id)?;
        let caret = match steps.last() {
            Some(step) => step.caret,
            None => 0,
        };
        Ok(TypeReport {
            value,
            caret,
            steps,
        })
    }

    pub fn click_add_series(&mut self) -> Result<(), String> {
        let mut dialog = self.take_dialog()?;
        let index = dialog.working.series.len();
        let base = translate(
            self.translate,
            &mut self.seen_keys,
            "slides-charts-series",
            "Series",
            &[],
        );
        let values = vec![0.0; dialog.working.categories.len()];
        dialog.working.series.push(Series {
            id: format!("s{}", index + 1),
            name: format!("{base} {}", index + 1),
            values,
            color: String::new(),
            axis: "primary".to_string(),
        });
        let result = self.rebuild_ui(&mut dialog);
        self.dialog = Some(dialog);
        result
    }

    pub fn click_add_category(&mut self) -> Result<(), String> {
        let mut dialog = self.take_dialog()?;
        let index = dialog.working.categories.len();
        let base = translate(
            self.translate,
            &mut self.seen_keys,
            "slides-charts-category",
            "Category",
            &[],
        );
        dialog.working.categories.push(format!("{base} {}", index + 1));
        for series in &mut dialog.working.series {
            series.values.push(0.0);
        }
        let result = self.rebuild_ui(&mut dialog);
        self.dialog = Some(dialog);
        result
    }

    pub fn click_remove_series(&mut self, index: usize) -> Result<(), String> {
        let mut dialog = self.take_dialog()?;
        if index >= dialog.working.series.len() {
            self.dialog = Some(dialog);
            return Err(format!("series {index} missing"));
        }
        dialog.working.series.remove(index);
        let result = self.rebuild_ui(&mut dialog);
        self.dialog = Some(dialog);
        result
    }

    pub fn remove_button_label(&mut self, index: usize) -> Result<String, String> {
        {
            let dialog = self.dialog_ref()?;
            if index >= dialog.working.series.len() {
                return Err(format!("remove button {index} missing"));
            }
        }
        Ok(translate(
            self.translate,
            &mut self.seen_keys,
            "slides-charts-remove-series",
            "Remove series { $n }",
            &[("n", (index + 1).to_string())],
        ))
    }

}
