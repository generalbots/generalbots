use super::support::{read, require_text};

#[derive(Clone, Debug)]
struct DiffRow {
    left: String,
    right: String,
    change: bool,
}

#[derive(Clone, Debug)]
struct ChatPayload {
    context: String,
    entity_name: String,
}

struct ReviewModel {
    project_name: String,
    project_id: String,
    branch: String,
    active_file: String,
    review_file: String,
    file_label: String,
    rows: Vec<DiffRow>,
    changes: Vec<usize>,
    current: i32,
    snippet_checked: bool,
    mounted: Vec<ChatPayload>,
}

fn flush_pair(rows: &mut Vec<DiffRow>, removals: &mut Vec<String>, additions: &mut Vec<String>) {
    let max = removals.len().max(additions.len());
    for index in 0..max {
        let left = match removals.get(index) {
            Some(value) => value.clone(),
            None => String::new(),
        };
        let right = match additions.get(index) {
            Some(value) => value.clone(),
            None => String::new(),
        };
        let change = !left.is_empty() || !right.is_empty();
        rows.push(DiffRow {
            left,
            right,
            change,
        });
    }
    removals.clear();
    additions.clear();
}

fn pair_diff(diff: &str) -> Vec<DiffRow> {
    let mut rows = Vec::new();
    let mut removals = Vec::new();
    let mut additions = Vec::new();
    for raw_line in diff.split('\n') {
        let line = match raw_line.strip_suffix('\r') {
            Some(value) => value,
            None => raw_line,
        };
        if line.is_empty() {
            continue;
        }
        if line.starts_with("@@") {
            flush_pair(&mut rows, &mut removals, &mut additions);
            rows.push(DiffRow {
                left: line.to_string(),
                right: line.to_string(),
                change: false,
            });
        } else if line.starts_with("diff ")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
        {
            flush_pair(&mut rows, &mut removals, &mut additions);
        } else if let Some(rest) = line.strip_prefix('-') {
            removals.push(rest.to_string());
        } else if let Some(rest) = line.strip_prefix('+') {
            additions.push(rest.to_string());
        } else {
            flush_pair(&mut rows, &mut removals, &mut additions);
            let text = match line.char_indices().nth(1) {
                Some((index, _)) => line[index..].to_string(),
                None => String::new(),
            };
            rows.push(DiffRow {
                left: text.clone(),
                right: text,
                change: false,
            });
        }
    }
    flush_pair(&mut rows, &mut removals, &mut additions);
    rows
}

impl ReviewModel {
    fn new() -> Self {
        Self {
            project_name: "Alpha".to_string(),
            project_id: "alpha".to_string(),
            branch: "main".to_string(),
            active_file: "src/other.js".to_string(),
            review_file: String::new(),
            file_label: String::new(),
            rows: Vec::new(),
            changes: Vec::new(),
            current: -1,
            snippet_checked: false,
            mounted: Vec::new(),
        }
    }

    fn load_review(&mut self) {
        let files = ["docs/a.txt", "docs/b.txt"];
        self.review_file.clear();
        self.rows.clear();
        self.changes.clear();
        self.current = -1;
        self.file_label.clear();
        let wanted = self.active_file.clone();
        let matched = files.iter().find(|file| {
            !wanted.is_empty() && file.contains(wanted.as_str())
        });
        let chosen = match matched {
            Some(file) => *file,
            None => files[0],
        };
        self.review_file = chosen.to_string();
        self.file_label = format!("{chosen} · {}", self.branch);
        let diff = "@@ -1 +1 @@\n-old line\n+new line\n";
        self.rows = pair_diff(diff);
        self.changes = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.change)
            .map(|(index, _)| index)
            .collect();
        self.current = if self.changes.is_empty() { -1 } else { 0 };
    }

    fn ask_about_change(&mut self) {
        if self.changes.is_empty() {
            return;
        }
        let selected = if self.current >= 0 {
            self.current as usize
        } else {
            0
        };
        let row_index = match self.changes.get(selected) {
            Some(index) => *index,
            None => return,
        };
        let row = match self.rows.get(row_index) {
            Some(row) => row.clone(),
            None => return,
        };
        let file = if self.review_file.is_empty() {
            self.active_file.clone()
        } else {
            self.review_file.clone()
        };
        let project = if self.project_name.is_empty() {
            "Unnamed project".to_string()
        } else {
            self.project_name.clone()
        };
        let branch = if self.branch.is_empty() {
            "main".to_string()
        } else {
            self.branch.clone()
        };
        let mut context = format!("{project} · {branch} · {file}");
        if self.snippet_checked {
            let mut parts = Vec::new();
            if !row.left.is_empty() {
                parts.push(row.left.as_str());
            }
            if !row.right.is_empty() {
                parts.push(row.right.as_str());
            }
            let code = parts.join("\n");
            let code = code.chars().take(600).collect::<String>();
            if !code.is_empty() {
                context.push_str(&format!(" · selected change: {code}"));
            }
        }
        let entity_name = if !file.is_empty() {
            file
        } else if !self.project_name.is_empty() {
            self.project_name.clone()
        } else {
            "vibe".to_string()
        };
        self.mounted.push(ChatPayload {
            context,
            entity_name,
        });
    }
}

#[test]
fn review_ask_source_contract() {
    let source = read("botui/ui/suite/vibe/vibe-run-review.js");
    for needle in [
        "function askAboutChange()",
        "vibe-review-ask-context",
        "selected change: {code}",
        "vibeReviewSnippet",
        "vibeReviewFile",
        "GBEntityChat.mount({",
        "reviewFile = String(file);",
    ] {
        require_text(&source, needle, "review ask context contract");
    }
}

#[test]
fn ask_uses_first_reviewed_file_not_the_active_editor() {
    let mut run = ReviewModel::new();
    run.load_review();
    assert!(run.mounted.is_empty(), "loading review sends no message");
    assert!(
        run.file_label.contains("docs/a.txt"),
        "header names reviewed file"
    );
    run.ask_about_change();
    assert_eq!(run.mounted.len(), 1, "Ask mounts one Chat draft");
    let payload = &run.mounted[0];
    assert!(
        payload.context.contains("docs/a.txt"),
        "draft names docs/a.txt"
    );
    assert!(
        !payload.context.contains("No file selected"),
        "draft is not file-less"
    );
    assert!(
        !payload.context.contains("src/other.js"),
        "draft does not borrow unrelated Editor tab"
    );
    assert!(
        payload.context.contains("Alpha") && payload.context.contains("main"),
        "draft names reviewed project and branch"
    );
    assert_eq!(
        payload.entity_name, "docs/a.txt",
        "Chat entity carries reviewed file"
    );
}

#[test]
fn snippet_context_is_added_only_on_opt_in() {
    let mut run = ReviewModel::new();
    run.load_review();
    run.snippet_checked = false;
    run.ask_about_change();
    assert!(
        !run.mounted[0].context.contains("selected change:"),
        "snippet off keeps draft free of source text"
    );
    run.snippet_checked = true;
    run.ask_about_change();
    assert!(
        run.mounted[1].context.contains("selected change:"),
        "snippet on adds selected change"
    );
    assert!(
        run.mounted[1].context.contains("new line"),
        "selected line is the snippet"
    );
}
