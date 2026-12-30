use super::support::{check, require_source};
use std::collections::HashSet;

const SOURCE: &str = "botui/ui/suite/js/bulk-selection.js";

#[test]
fn bulk_selection_source_pins_scope_preview_and_retry() {
    require_source(
        SOURCE,
        &[
            ("module export", r#"window\.GBBulkSelection = \{"#),
            ("create", r#"create: create"#),
            ("default chunk", r#"DEFAULT_CHUNK = 500"#),
            ("no rows selected", r#"bulk-scope-none", "No rows selected""#),
            ("page scope", r#"bulk-scope-page", "\{\$count\} selected on this page""#),
            ("mixed scope", r#"bulk-scope-mixed", "\{\$count\} selected, \{\$offPage\} outside this page""#),
            ("selected page notice", r#"bulk-selected-page", "Selected \{\$count\} rows on this page""#),
            ("cleared notice", r#"bulk-cleared", "Selection cleared""#),
            ("preview delete", r#"bulk-preview-delete",\s*"Delete \{\$count\} selected records\? \{\$offPage\} are outside the current page\. This cannot be undone\."#),
            ("filters changed notice", r#"Filters changed\. Selection cleared — review the new rows before acting\."#),
            ("summary", r#"bulk-result-summary",\s*"Succeeded \{\$succeeded\}, skipped \{\$skipped\}, failed \{\$failed\}\."#),
            ("retry label", r#"bulk-retry-failed", "Retry \{\$count\} failed""#),
            ("run batched", r#"function runBatched\(ids, submit, chunkSize\)"#),
            ("chunk splice", r#"var chunk = queue\.splice\(0, size\)"#),
            ("updated add", r#"result\.succeeded \+= \(Number\(res\.updated\) \|\| 0\) \+ \(Number\(res\.deleted\) \|\| 0\)"#),
            ("skipped count", r#"result\.skipped \+= skipped\.length"#),
            ("failed count", r#"result\.failed \+= failed\.length"#),
            ("resolved set", r#"var resolved = new Set\(skipped\.concat\(failed\)\)"#),
            ("successful leave selection", r#"if \(!resolved\.has\(id\)\) selected\.delete\(id\)"#),
            ("network failure chunk", r#"result\.failed \+= chunk\.length"#),
            ("retry ids", r#"retryIds = finalResult\.failedIds\.slice\(\)"#),
            ("retry uses last submit", r#"return runBatched\(ids, lastSubmit\)"#),
            ("filters clear", r#"function filtersChanged\(\)"#),
            ("page checkbox", r#"selectAllEl\.indeterminate = checked > 0 && checked < boxes\.length"#),
            ("offpage count", r#"Math\.max\(0, selected\.size - visibleSelected\(\)\)"#),
        ],
    );
}

#[derive(Clone)]
struct SubmitResult {
    updated: usize,
    deleted: usize,
    skipped: Vec<String>,
    failed: Vec<String>,
    error: bool,
}

impl SubmitResult {
    fn ok(updated: usize, skipped: &[&str], failed: &[&str]) -> Self {
        Self {
            updated,
            deleted: 0,
            skipped: skipped.iter().map(|id| (*id).to_string()).collect(),
            failed: failed.iter().map(|id| (*id).to_string()).collect(),
            error: false,
        }
    }

    fn error() -> Self {
        Self { updated: 0, deleted: 0, skipped: Vec::new(), failed: Vec::new(), error: true }
    }
}

struct BulkSelection {
    selected: Vec<String>,
    page_ids: Vec<String>,
    retry_ids: Vec<String>,
    page_checkboxes: Vec<(String, bool)>,
    select_all_checked: bool,
    select_all_indeterminate: bool,
    count_text: String,
    retry_hidden: bool,
    retry_disabled: bool,
    retry_text: String,
    notices: Vec<String>,
    chunk_size: usize,
    last_chunks: Vec<Vec<String>>,
}

impl BulkSelection {
    fn new(chunk_size: usize) -> Self {
        let mut selection = Self {
            selected: Vec::new(),
            page_ids: Vec::new(),
            retry_ids: Vec::new(),
            page_checkboxes: Vec::new(),
            select_all_checked: false,
            select_all_indeterminate: false,
            count_text: String::new(),
            retry_hidden: true,
            retry_disabled: true,
            retry_text: String::new(),
            notices: Vec::new(),
            chunk_size,
            last_chunks: Vec::new(),
        };
        selection.sync();
        selection.update_retry();
        selection
    }

    fn set_page(&mut self, ids: &[&str]) {
        self.page_checkboxes = ids
            .iter()
            .map(|id| ((*id).to_string(), self.selected.iter().any(|s| s == id)))
            .collect();
        self.sync();
    }

    fn visible_selected(&self) -> usize {
        self.page_checkboxes.iter().filter(|(_, checked)| *checked).count()
    }

    fn off_page_count(&self) -> usize {
        self.selected.len().saturating_sub(self.visible_selected())
    }

    fn update_count(&mut self) {
        let off = self.off_page_count();
        if self.selected.is_empty() {
            self.count_text = "No rows selected".into();
        } else if off == 0 {
            self.count_text = format!("{} selected on this page", self.selected.len());
        } else {
            self.count_text = format!("{} selected, {} outside this page", self.selected.len(), off);
        }
    }

    fn sync(&mut self) {
        self.page_ids = self.page_checkboxes.iter().map(|(id, _)| id.clone()).collect();
        let selected: HashSet<String> = self.selected.iter().cloned().collect();
        for (id, checked) in &mut self.page_checkboxes {
            *checked = selected.contains(id);
        }
        let boxes = self.page_checkboxes.len();
        let checked = self.visible_selected();
        self.select_all_checked = boxes > 0 && checked == boxes;
        self.select_all_indeterminate = checked > 0 && checked < boxes;
        self.update_count();
    }

    fn update_retry(&mut self) {
        self.retry_hidden = self.retry_ids.is_empty();
        self.retry_disabled = self.retry_ids.is_empty();
        self.retry_text = format!("Retry {} failed", self.retry_ids.len());
    }

    fn select_page(&mut self) {
        let mut added = 0usize;
        for (id, _) in &self.page_checkboxes {
            if !self.selected.iter().any(|s| s == id) {
                added += 1;
                self.selected.push(id.clone());
            }
        }
        self.retry_ids.clear();
        self.update_retry();
        self.sync();
        if added > 0 {
            self.notices.push(format!("Selected {added} rows on this page"));
        }
    }

    fn set_checkbox(&mut self, id: &str, checked: bool) {
        if let Some((_, state)) = self.page_checkboxes.iter_mut().find(|(key, _)| key == id) {
            *state = checked;
        }
        if checked {
            if !self.selected.iter().any(|s| s == id) {
                self.selected.push(id.to_string());
            }
        } else {
            self.selected.retain(|s| s != id);
        }
        self.sync();
    }

    fn preview_delete(&self) -> String {
        format!(
            "Delete {} selected records? {} are outside the current page. This cannot be undone.",
            self.selected.len(),
            self.off_page_count()
        )
    }

    fn filters_changed(&mut self) {
        let had = !self.selected.is_empty();
        self.selected.clear();
        self.retry_ids.clear();
        self.update_retry();
        self.sync();
        if had {
            self.notices.push(
                "Filters changed. Selection cleared — review the new rows before acting.".to_string(),
            );
        }
    }

    fn summary(&self, result: &Outcome) -> String {
        format!(
            "Succeeded {}, skipped {}, failed {}.",
            result.succeeded, result.skipped, result.failed
        )
    }

    fn run_batched<F>(&mut self, ids: &[String], mut submit: F, chunk_size: Option<usize>) -> Outcome
    where
        F: FnMut(&[String]) -> SubmitResult,
    {
        let size = chunk_size.unwrap_or(self.chunk_size);
        let mut queue: Vec<String> = ids.to_vec();
        let mut result = Outcome::default();
        self.retry_ids.clear();
        while !queue.is_empty() {
            let take = size.min(queue.len());
            let chunk: Vec<String> = queue.drain(..take).collect();
            self.last_chunks.push(chunk.clone());
            let response = submit(&chunk);
            if response.error {
                result.failed += chunk.len();
                result.failed_ids.extend(chunk);
            } else {
                result.succeeded += response.updated + response.deleted;
                result.skipped += response.skipped.len();
                result.failed += response.failed.len();
                result.skipped_ids.extend(response.skipped.clone());
                result.failed_ids.extend(response.failed.clone());
                let resolved: HashSet<String> = response
                    .skipped
                    .into_iter()
                    .chain(response.failed.into_iter())
                    .collect();
                for id in &chunk {
                    if !resolved.contains(id) {
                        self.selected.retain(|selected| selected != id);
                    }
                }
            }
            self.sync();
        }
        self.retry_ids = result.failed_ids.clone();
        self.update_retry();
        result
    }
}

#[derive(Default)]
struct Outcome {
    succeeded: usize,
    skipped: usize,
    failed: usize,
    failed_ids: Vec<String>,
    skipped_ids: Vec<String>,
}

#[test]
fn bulk_selection_fixture_scopes_filters_and_retries_chunks() {
    let mut selection = BulkSelection::new(3);
    selection.set_page(&["1", "2", "3"]);
    check(selection.count_text == "No rows selected", "empty selection says so explicitly");
    check(selection.selected.len() == 0, "nothing is selected initially");

    selection.select_page();
    check(selection.selected.len() == 3, "Select this page selects the visible page");
    check(selection.selected.join(",") == "1,2,3", "selected ids are the rendered page ids");
    check(selection.count_text == "3 selected on this page", "scope and count are labelled before acting");
    check(selection.notices.contains(&"Selected 3 rows on this page".to_string()), "page selection is announced once");
    check(selection.select_all_checked, "the page checkbox reflects a full page");

    selection.set_checkbox("1", false);
    check(selection.selected.len() == 2, "unchecking one row removes only that row");
    check(selection.count_text == "2 selected on this page", "count follows a row toggle");
    check(selection.select_all_indeterminate, "a partial page shows the mixed state");

    selection.set_page(&["4", "5"]);
    check(selection.page_ids.join(",") == "4,5", "the rendered page ids are re-read after a swap");
    check(selection.selected.len() == 2, "rows from the previous page stay selected");
    check(selection.count_text == "2 selected, 2 outside this page", "off-page rows are counted out loud");

    let preview = selection.preview_delete();
    check(preview.contains("Delete 2 selected records"), "delete preview states the count");
    check(preview.contains("2 are outside the current page"), "delete preview states the off-page part");
    check(preview.contains("cannot be undone"), "delete preview states the irreversible consequence");

    selection.filters_changed();
    check(selection.selected.is_empty(), "a filter change clears the selection");
    check(selection.count_text == "No rows selected", "cleared selection is labelled again");
    check(selection.notices.contains(&"Filters changed. Selection cleared — review the new rows before acting.".to_string()), "filter invalidation asks for a fresh review");
    check(selection.retry_hidden, "clearing also clears a failed-row retry");

    selection.set_page(&["1", "2", "3"]);
    selection.select_page();
    selection.set_page(&["4", "5", "6"]);
    selection.select_page();
    selection.set_page(&["7"]);
    selection.select_page();
    check(selection.selected.len() == 7, "three pages, including a partial last page, are selected");

    let ids = selection.selected.clone();
    let result = selection.run_batched(
        &ids,
        |chunk| match chunk.first().map(String::as_str) {
            Some("4") => SubmitResult::ok(2, &[], &["5"]),
            Some("7") => SubmitResult::error(),
            _ => SubmitResult::ok(2, &["3"], &[]),
        },
        Some(3),
    );
    check(selection.last_chunks.len() == 3, "the operation is chunked into three submissions");
    check(selection.last_chunks[2].len() == 1, "the final page is partial");
    check(result.succeeded == 4, "succeeded total counts updates");
    check(result.skipped == 1, "skipped total counts the denied row");
    check(result.failed == 2, "failed total counts the failed chunk");
    check(result.skipped_ids == vec!["3".to_string()], "skipped ids stay listed for reporting");
    check(selection.summary(&result) == "Succeeded 4, skipped 1, failed 2.", "the result summary is one sentence");
    check(!selection.retry_hidden && selection.retry_text == "Retry 2 failed", "only failed rows offer a retry");
    check(selection.selected.join(",") == "3,5,7", "successful rows leave the selection; denied and failed stay");
    check(!selection.retry_disabled, "retry is enabled while unresolved rows exist");

    // Track the original submit closure shape through a small re-run helper.
    let retry_ids = selection.retry_ids.clone();
    let retry_result = selection.run_batched(
        &retry_ids,
        |_chunk| SubmitResult::ok(2, &["3"], &[]),
        None,
    );
    check(selection.last_chunks.len() == 4 && selection.last_chunks[3].join(",") == "5,7", "retry resubmits only unresolved eligible rows");
    check(retry_result.succeeded == 2, "retry reports its own success total");
    check(selection.selected.join(",") == "3", "retried rows leave the selection; the denied row stays out of the retry");
    check(selection.retry_hidden, "retry disappears once nothing is unresolved");
}
