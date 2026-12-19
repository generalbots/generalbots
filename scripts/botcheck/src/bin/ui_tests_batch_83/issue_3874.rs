use super::support::{read, require_text, suite};

#[test]
fn edge_3874_slides_charts_columns_share_tracks_and_labels() {
    let editor = suite("slides/modules/82_charts_editor.js");
    let css = suite("slides/slides-charts.css");
    let locale = read("botlib/locales/en/slides-charts.ftl");

    require_text(&editor, "grid.className = \"gbch-grid\";", "data grid root");
    require_text(&editor, "setVar(grid, \"--gbch-template\",", "shared template custom property");
    require_text(&editor, "\"repeat(\" + (working.series.length + 1) + \", minmax(var(--gbch-track-min, 132px), 1fr))\");", "template counts category plus series");
    require_text(&editor, "setVar(grid, \"--gbch-cols\", String(working.series.length + 1));", "column count custom property");
    require_text(&editor, "head.className = \"gbch-grid-row gbch-grid-head\";", "header consumes shared row class");
    require_text(&editor, "row.className = \"gbch-grid-row\";", "data rows consume shared row class");
    require_text(&editor, "cell.className = \"gbch-grid-cell\";", "header cell wrapper");
    require_text(&editor, "cell.appendChild(input);", "series name input inside series column");
    require_text(&editor, "U.button(\"slides-charts-remove\", \"Remove\", function () {", "remove button factory");
    require_text(&editor, "cell.appendChild(remove);", "remove button stays inside its series column");
    require_text(&editor, "working.series.splice(index, 1); redraw(true);", "remove drops the matching series");
    require_text(&editor, "var label = document.createElement(\"input\");", "category row label is a direct input");
    require_text(&editor, "row.appendChild(label);", "category input is row child zero");
    require_text(&editor, "var cell = document.createElement(\"input\");", "value cell input");
    require_text(&editor, "cell.type = \"number\";", "numeric value input");
    require_text(&editor, "row.appendChild(cell);", "value input is a direct row child");
    require_text(&editor, "working.series[index].name = input.value;", "series rename updates model");
    require_text(&editor, "working.categories[rowIndex] = label.value;", "category rename updates model");
    require_text(&editor, "syncLabels();", "edits relabel dependent fields");
    require_text(&editor, "working.series.push({", "add series appends model column");
    require_text(&editor, "working.categories.push(C.tr(\"slides-charts-category\", \"Category\") + \" \" + (working.categories.length + 1));", "add category appends model row");
    require_text(&editor, "return name || C.tr(\"slides-charts-series\", \"Series\") + \" \" + (index + 1);", "series fallback name");
    require_text(&editor, "return name || C.tr(\"slides-charts-category\", \"Category\") + \" \" + (index + 1);", "category fallback name");
    require_text(&editor, "ariaLabel(input, \"slides-charts-series-name-n\",", "series header label key");
    require_text(&editor, "\"Series { $n } name\", { n: index + 1 });", "series header label fallback");
    require_text(&editor, "ariaLabel(removeButtons[index], \"slides-charts-remove-series\",", "remove button label key");
    require_text(&editor, "\"Remove series { $n }\", { n: index + 1 });", "remove button label fallback");
    require_text(&editor, "ariaLabel(input, \"slides-charts-category-n\", \"Category { $n }\", { n: rowIndex + 1 });", "category label key and fallback");
    require_text(&editor, "ariaLabel(input, \"slides-charts-value-labelled\",", "value label key");
    require_text(&editor, "\"Value for { $series }, { $category }\", {", "value label names series and category");
    require_text(&editor, "series: seriesLabel(working, seriesIndex),", "value label series parameter");
    require_text(&editor, "category: categoryLabel(working, rowIndex)", "value label category parameter");

    fn css_rule<'a>(css: &'a str, selector: &str) -> &'a str {
        let needle = format!("{selector} {{");
        match css.find(&needle) {
            Some(start) => match css[start..].find('}') {
                Some(offset) => &css[start..start + offset + 1],
                None => &css[start..],
            },
            None => "",
        }
    }
    let grid_rule = css_rule(&css, ".gbch-grid");
    let row_rule = css_rule(&css, ".gbch-grid-row");
    let cell_rule = css_rule(&css, ".gbch-grid-cell");
    let field_rule = css_rule(&css, ".gbch-grid-row input");
    assert!(grid_rule.contains("overflow-x: auto"), "grid scrolls horizontally");
    assert!(grid_rule.contains("--gbch-track-min: 132px"), "grid track minimum token");
    assert!(row_rule.contains("display: grid"), "rows use grid layout");
    assert!(row_rule.contains("grid-template-columns: var(--gbch-template"), "rows share one template");
    assert!(row_rule.contains("min-width: calc(var(--gbch-cols"), "rows keep scroll floor");
    assert!(!row_rule.contains("display: flex"), "rows no longer size columns independently");
    assert!(!cell_rule.contains("min-width: 130px"), "header cells no longer force 130px");
    assert!(cell_rule.contains("min-width: 0"), "cells shrink within shared track");
    assert!(!field_rule.contains("max-width: 130px"), "value inputs no longer cap independently");
    assert!(field_rule.contains("width: 100%"), "value inputs fill their track");
    require_text(&css, ".gbch-grid { --gbch-track-min: 112px; }", "narrow viewport lowers one token");
    require_text(&locale, "slides-charts-value-labelled = Value for { $series }, { $category }", "English value catalog");
    require_text(&locale, "slides-charts-series-name-n = Series { $n } name", "English series label catalog");
    require_text(&locale, "slides-charts-remove-series = Remove series { $n }", "English remove label catalog");
    require_text(&locale, "slides-charts-category-n = Category { $n }", "English category label catalog");

    #[derive(Clone, Debug, PartialEq)]
    struct Series {
        id: usize,
        name: String,
        values: Vec<f64>,
    }
    #[derive(Clone, Debug)]
    struct ChartGrid {
        categories: Vec<String>,
        series: Vec<Series>,
        next_series_id: usize,
    }
    impl ChartGrid {
        fn new() -> Self {
            Self {
                categories: vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string()],
                series: vec![Series {
                    id: 1,
                    name: "Series 1".to_string(),
                    values: vec![12.0, 19.0, 15.0],
                }],
                next_series_id: 2,
            }
        }
        fn header_cells(&self) -> usize {
            self.series.len() + 1
        }
        fn row_children(&self) -> usize {
            self.series.len() + 1
        }
        fn template(&self) -> String {
            format!(
                "repeat({}, minmax(var(--gbch-track-min, 132px), 1fr))",
                self.series.len() + 1
            )
        }
        fn cols_var(&self) -> String {
            (self.series.len() + 1).to_string()
        }
        fn add_series(&mut self) {
            let id = self.next_series_id;
            self.next_series_id += 1;
            let name = format!("Series {}", self.series.len() + 1);
            let values = vec![0.0; self.categories.len()];
            self.series.push(Series { id, name, values });
        }
        fn add_category(&mut self) {
            let name = format!("Category {}", self.categories.len() + 1);
            self.categories.push(name);
            for series in &mut self.series {
                series.values.push(0.0);
            }
        }
        fn rename_series(&mut self, index: usize, name: &str) {
            if let Some(series) = self.series.get_mut(index) {
                series.name = name.to_string();
            }
        }
        fn rename_category(&mut self, row: usize, name: &str) {
            if let Some(category) = self.categories.get_mut(row) {
                *category = name.to_string();
            }
        }
        fn set_value(&mut self, row: usize, series_index: usize, value: f64) {
            if let Some(series) = self.series.get_mut(series_index) {
                if let Some(cell) = series.values.get_mut(row) {
                    *cell = value;
                }
            }
        }
        fn remove_series(&mut self, index: usize) {
            if index < self.series.len() {
                self.series.remove(index);
            }
        }
        fn series_label(&self, index: usize) -> String {
            match self.series.get(index) {
                Some(series) => {
                    let trimmed = series.name.trim();
                    if trimmed.is_empty() {
                        format!("Series {}", index + 1)
                    } else {
                        trimmed.to_string()
                    }
                }
                None => format!("Series {}", index + 1),
            }
        }
        fn category_label(&self, row: usize) -> String {
            match self.categories.get(row) {
                Some(category) => {
                    let trimmed = category.trim();
                    if trimmed.is_empty() {
                        format!("Category {}", row + 1)
                    } else {
                        trimmed.to_string()
                    }
                }
                None => format!("Category {}", row + 1),
            }
        }
        fn aria_name(&self, index: usize) -> String {
            format!("Series {} name", index + 1)
        }
        fn aria_remove(&self, index: usize) -> String {
            format!("Remove series {}", index + 1)
        }
        fn aria_category(&self, row: usize) -> String {
            format!("Category {}", row + 1)
        }
        fn value_label(&self, row: usize, series_index: usize, localized: bool) -> String {
            let fallback = format!(
                "Value for {}, {}",
                self.series_label(series_index),
                self.category_label(row)
            );
            if localized {
                format!("LOC {fallback}")
            } else {
                fallback
            }
        }
        fn all_value_labels(&self, localized: bool) -> Vec<String> {
            let mut out = Vec::new();
            for row in 0..self.categories.len() {
                for series_index in 0..self.series.len() {
                    out.push(self.value_label(row, series_index, localized));
                }
            }
            out
        }
        fn saved(&self) -> Vec<(String, Vec<f64>)> {
            self.series
                .iter()
                .map(|series| (series.name.clone(), series.values.clone()))
                .collect()
        }
    }

    fn unique_label_count(labels: &[String]) -> usize {
        let mut count = 0usize;
        for (index, label) in labels.iter().enumerate() {
            if !labels[..index].iter().any(|seen| seen == label) {
                count += 1;
            }
        }
        count
    }

    let mut grid = ChartGrid::new();
    assert_eq!(grid.template(), "repeat(2, minmax(var(--gbch-track-min, 132px), 1fr))");
    assert_eq!(grid.cols_var(), "2");
    assert_eq!(grid.categories.len() + 1, 4, "header plus three categories");
    assert_eq!(grid.header_cells(), 2);
    assert_eq!(grid.row_children(), 2);

    let mut identity = ChartGrid::new();
    identity.add_series();
    identity.add_series();
    assert_eq!(identity.header_cells(), 4, "three series plus category column");
    assert_eq!(identity.row_children(), 4);
    identity.rename_series(0, "Alpha");
    identity.rename_series(1, "Beta");
    identity.rename_series(2, "Gamma");
    identity.set_value(0, 0, 11.0);
    identity.set_value(0, 1, 22.0);
    identity.set_value(0, 2, 33.0);
    identity.set_value(1, 0, 44.0);
    identity.set_value(1, 1, 55.0);
    identity.set_value(1, 2, 66.0);
    let saved_identity = identity.saved();
    assert!(saved_identity.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",") == "Alpha,Beta,Gamma");
    assert_eq!(saved_identity[0].1[0], 11.0);
    assert_eq!(saved_identity[1].1[0], 22.0);
    assert_eq!(saved_identity[2].1[0], 33.0);
    assert_eq!(saved_identity[0].1[1], 44.0);
    assert_eq!(saved_identity[1].1[1], 55.0);
    assert_eq!(saved_identity[2].1[1], 66.0);
    assert!(identity.template().starts_with("repeat(4,"));

    let mut labels = ChartGrid::new();
    labels.add_series();
    labels.add_series();
    labels.rename_series(0, "Revenue");
    labels.rename_series(1, "Costs");
    labels.rename_series(2, "Margin");
    labels.rename_category(0, "January");
    labels.rename_category(1, "February");
    assert_eq!(labels.value_label(0, 0, true), "LOC Value for Revenue, January");
    assert_eq!(labels.aria_name(1), "Series 2 name");
    assert_eq!(labels.aria_remove(1), "Remove series 2");
    assert_eq!(labels.aria_category(0), "Category 1");
    let all_labels = labels.all_value_labels(true);
    assert_eq!(all_labels.len(), 9, "three series by three categories");
    assert!(all_labels.iter().all(|label| label != "Value"));
    assert_eq!(unique_label_count(&all_labels), all_labels.len(), "every value field has a distinct name");
    let stable_id = labels.series[0].id;
    labels.rename_series(0, "Receita");
    assert_eq!(labels.series[0].id, stable_id);
    assert_eq!(labels.series.len(), 3);
    assert_eq!(labels.value_label(0, 0, true), "LOC Value for Receita, January");
    labels.rename_series(2, "");
    assert_eq!(labels.value_label(0, 2, true), "LOC Value for Series 3, January");

    let mut removal = ChartGrid::new();
    removal.add_series();
    removal.add_series();
    removal.rename_series(0, "A");
    removal.rename_series(1, "B");
    removal.rename_series(2, "C");
    removal.set_value(0, 0, 1.0);
    removal.set_value(0, 1, 2.0);
    removal.set_value(0, 2, 3.0);
    removal.set_value(1, 0, 4.0);
    removal.set_value(1, 1, 5.0);
    removal.set_value(1, 2, 6.0);
    removal.remove_series(1);
    assert_eq!(removal.header_cells(), 3, "removing a series drops one header column");
    assert_eq!(removal.series[0].name, "A");
    assert_eq!(removal.series[1].name, "C");
    assert_eq!(removal.aria_remove(1), "Remove series 2");
    let saved_removal = removal.saved();
    assert!(saved_removal.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(",") == "A,C");
    assert_eq!(&saved_removal[0].1[..2], &[1.0, 4.0]);
    assert_eq!(&saved_removal[1].1[..2], &[3.0, 6.0]);

    let mut six = ChartGrid::new();
    for _ in 0..5 {
        six.add_series();
    }
    assert_eq!(six.header_cells(), 7, "six series plus category column");
    assert_eq!(six.row_children(), 7);
    assert!(six.template().starts_with("repeat(7,"));
    assert_eq!(six.cols_var(), "7");
    let six_labels = six.all_value_labels(false);
    assert_eq!(six_labels.len(), 18);
    assert_eq!(unique_label_count(&six_labels), six_labels.len());
    assert_eq!(six.value_label(2, 5, false), "Value for Series 6, Q3");
}
