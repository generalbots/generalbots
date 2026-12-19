use super::plan_calendar::{
    ny_add_days, ny_civil_date, ny_days_between, ny_start_of_day,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GanttTask {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub start: i64,
    pub end: i64,
    pub progress: i64,
    pub assignee: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub day_num: String,
    pub day_name: String,
    pub is_text_node: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub id: String,
    pub role: String,
    pub tabindex: String,
    pub aria_label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GanttRow {
    pub id: String,
    pub title: String,
    pub label_dates: String,
    pub label_meta: String,
    pub bar: Bar,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GanttView {
    pub empty: bool,
    pub scroll_id: u64,
    pub scroll_label: String,
    pub headers: Vec<Header>,
    pub rows: Vec<GanttRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub role: String,
    pub aria_live: String,
    pub retry_label: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GanttDomState {
    pub view: Option<GanttView>,
    pub failure: Option<Failure>,
    pub selected: Option<String>,
    next_scroll: u64,
}

fn status_label(status: &str) -> &'static str {
    match status {
        "todo" => "A Fazer",
        "inprogress" => "Em Andamento",
        "review" => "Em Revisão",
        "done" => "Concluído",
        _ => "A Fazer",
    }
}

fn build_view(tasks: &[GanttTask], today: i64, scroll_id: u64) -> GanttView {
    if tasks.is_empty() {
        return GanttView {
            empty: true,
            scroll_id,
            scroll_label: String::new(),
            headers: Vec::new(),
            rows: Vec::new(),
        };
    }
    let mut sorted = tasks.to_vec();
    sorted.sort_by_key(|task| task.start);
    let mut start = today;
    let mut end = ny_add_days(today, 30);
    for task in &sorted {
        start = start.min(task.start);
        end = end.max(task.end);
    }
    let start = ny_start_of_day(start);
    let total_days = std::cmp::max(7, ny_days_between(start, end) + 4);
    let start_date = ny_civil_date(start);
    let mut headers = Vec::new();
    for offset in 0..total_days {
        let date = start_date.add_days(offset);
        headers.push(Header {
            day_num: date.day.to_string(),
            day_name: date.weekday_narrow().to_string(),
            is_text_node: true,
        });
    }
    let mut rows = Vec::new();
    for task in &sorted {
        let task_start = ny_civil_date(task.start);
        let task_end = ny_civil_date(task.end);
        let dates = format!(
            "{} – {}",
            task_start.slash_day_month(),
            task_end.slash_day_month()
        );
        let meta = format!("{}%", task.progress);
        let aria_label = format!(
            "{} · {} to {} · {}",
            task.title,
            task_start.slash_day_month(),
            task_end.slash_day_month(),
            status_label(&task.status)
        );
        rows.push(GanttRow {
            id: task.id.clone(),
            title: task.title.clone(),
            label_dates: dates,
            label_meta: meta,
            bar: Bar {
                id: task.id.clone(),
                role: "button".to_string(),
                tabindex: "0".to_string(),
                aria_label,
                selected: false,
            },
        });
    }
    GanttView {
        empty: false,
        scroll_id,
        scroll_label: "Timeline".to_string(),
        headers,
        rows,
    }
}

impl GanttDomState {
    pub fn new() -> Self {
        Self {
            view: None,
            failure: None,
            selected: None,
            next_scroll: 1,
        }
    }

    pub fn render(&mut self, tasks: &[GanttTask], today: i64, fail_mid_render: bool) -> bool {
        if fail_mid_render {
            self.failure = Some(Failure {
                role: "status".to_string(),
                aria_live: "polite".to_string(),
                retry_label: "Retry".to_string(),
                message: "The timeline could not be drawn. The previous view is still shown."
                    .to_string(),
            });
            return false;
        }
        let id = self.next_scroll;
        self.next_scroll += 1;
        let view = build_view(tasks, today, id);
        self.failure = None;
        self.view = Some(view);
        true
    }

    pub fn retry(&mut self, tasks: &[GanttTask], today: i64) {
        self.render(tasks, today, false);
    }

    pub fn select(&mut self, id: &str) {
        self.selected = Some(id.to_string());
        if let Some(view) = self.view.as_mut() {
            for row in view.rows.iter_mut() {
                row.bar.selected = row.bar.id == id;
            }
        }
    }

    pub fn bar(&self, id: &str) -> Option<&Bar> {
        self.view
            .as_ref()
            .and_then(|view| view.rows.iter().find(|row| row.bar.id == id))
            .map(|row| &row.bar)
    }

    pub fn view_text(&self) -> String {
        match &self.view {
            None => String::new(),
            Some(view) => {
                let mut text = view.scroll_label.clone();
                for row in &view.rows {
                    text.push_str(&row.title);
                    text.push_str(&row.label_dates);
                    text.push_str(&row.label_meta);
                }
                text
            }
        }
    }
}
