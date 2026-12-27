//! Chart layout — a native chart element built by the editor, not by a payload.
//!
//! Both the insert dialog and prompt-to-deck generation build their chart
//! slides here, so a chart element always comes from this trusted builder: the
//! geometry, the palette and the point budget are fixed, and the payload only
//! chooses the chart kind, the labels and the values.

use crate::deckgen::spec::{sanitize_text, ChartKind, ChartSeriesSpec, ChartSpec};
use crate::types::{
    ChartData, ChartDataset, ElementContent, ElementStyle, PresentationTheme, Slide, SlideElement,
};
use crate::utils::create_content_slide;

const MAX_POINTS: usize = 12;
const MAX_SERIES: usize = 4;
const MAX_LABEL_CHARS: usize = 32;
const SERIES_SLOTS: usize = 4;

/// Series colours come from the theme, so a chart never introduces a colour
/// outside the deck palette.
fn palette(theme: &PresentationTheme) -> [String; SERIES_SLOTS] {
    [
        theme.colors.primary.clone(),
        theme.colors.secondary.clone(),
        theme.colors.accent.clone(),
        theme.colors.text_light.clone(),
    ]
}

/// The chart the insert dialog starts from: four quarters, one series.
pub fn placeholder_chart() -> ChartSpec {
    ChartSpec {
        kind: ChartKind::Column,
        title: "Chart title".to_string(),
        labels: vec![
            "Q1".to_string(),
            "Q2".to_string(),
            "Q3".to_string(),
            "Q4".to_string(),
        ],
        series: vec![ChartSeriesSpec {
            label: "Series 1".to_string(),
            values: vec![4.0, 6.0, 5.0, 8.0],
        }],
        illustrative: true,
    }
}

/// Builds the chart element a chart slide carries.
pub fn chart_element(chart: &ChartSpec, theme: &PresentationTheme) -> SlideElement {
    let colors = palette(theme);
    let points = chart.labels.len().min(MAX_POINTS);
    let labels: Vec<String> = chart
        .labels
        .iter()
        .take(points)
        .map(|label| sanitize_text(label, MAX_LABEL_CHARS))
        .collect();
    let datasets: Vec<ChartDataset> = chart
        .series
        .iter()
        .take(MAX_SERIES)
        .enumerate()
        .map(|(index, series)| ChartDataset {
            label: sanitize_text(&series.label, MAX_LABEL_CHARS),
            data: series
                .values
                .iter()
                .take(points)
                .copied()
                .map(|value| if value.is_finite() { value } else { 0.0 })
                .collect(),
            color: colors[index % SERIES_SLOTS].clone(),
            series_type: None,
            axis: None,
        })
        .collect();
    SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "chart".to_string(),
        x: 300.0,
        y: 150.0,
        width: 600.0,
        height: 330.0,
        rotation: 0.0,
        content: ElementContent {
            alt: None,
            text: Some(sanitize_text(&chart.title, 96)),
            html: None,
            src: None,
            crop: None,
            shape_type: None,
            chart_data: Some(ChartData {
                chart_type: chart.kind.as_str().to_string(),
                labels,
                datasets,
                boundary: None,
            }),
            table_data: None,
            text_run: None,
            paragraphs: Vec::new(),
        },
        style: ElementStyle {
            fill: None,
            stroke: None,
            stroke_width: None,
            opacity: None,
            shadow: None,
            font_family: Some(theme.fonts.body.clone()),
            font_size: Some(14.0),
            font_weight: None,
            font_style: None,
            text_align: Some("left".to_string()),
            vertical_align: Some("top".to_string()),
            color: Some(theme.colors.text.clone()),
            line_height: None,
            border_radius: None,
            rtl: None,
            bullet: None,
            font_scale: None,
        },
        animations: vec![],
        z_index: 3,
        locked: false,
    }
}

/// A chart slide keeps the content layout's heading, so a data page and a
/// bullet page share the same typography.
pub fn create_chart_slide(theme: &PresentationTheme, chart: &ChartSpec) -> Slide {
    let mut slide = create_content_slide(theme);
    slide.layout = "chart".to_string();
    slide.elements.push(chart_element(chart, theme));
    slide
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placeholder_chart_is_bounded() {
        let chart = placeholder_chart();
        assert!(chart.labels.len() <= MAX_POINTS);
        assert!(chart.series.len() <= MAX_SERIES);
        assert_eq!(chart.labels.len(), chart.series[0].values.len());
    }

    #[test]
    fn a_chart_element_carries_the_theme_palette() {
        let theme = crate::utils::create_default_theme();
        let element = chart_element(&placeholder_chart(), &theme);
        let data = element.content.chart_data.as_ref().expect("chart data");
        assert_eq!(data.labels, vec!["Q1", "Q2", "Q3", "Q4"]);
        assert_eq!(data.datasets[0].color, theme.colors.primary);
        assert!(element.content.html.is_none(), "a chart is never markup");
    }

    #[test]
    fn a_chart_slide_keeps_the_content_heading() {
        let theme = crate::utils::create_default_theme();
        let slide = create_chart_slide(&theme, &placeholder_chart());
        assert_eq!(slide.layout, "chart");
        assert_eq!(
            slide.elements[0].content.text.as_deref(),
            Some("Slide Title")
        );
        assert_eq!(slide.elements[2].element_type, "chart");
    }

    #[test]
    fn an_oversized_chart_is_truncated_not_expanded() {
        let theme = crate::utils::create_default_theme();
        let huge = ChartSpec {
            kind: ChartKind::Bar,
            title: "Too many".to_string(),
            labels: (0..40).map(|index| index.to_string()).collect(),
            series: (0..9)
                .map(|index| ChartSeriesSpec {
                    label: format!("S{index}"),
                    values: (0..40).map(|_| 1.0).collect(),
                })
                .collect(),
            illustrative: false,
        };
        let element = chart_element(&huge, &theme);
        let data = element.content.chart_data.as_ref().expect("chart data");
        assert_eq!(data.labels.len(), MAX_POINTS);
        assert_eq!(data.datasets.len(), MAX_SERIES);
        assert_eq!(data.datasets[0].data.len(), MAX_POINTS);
        assert_eq!(data.chart_type, "horizontal");
    }
}
