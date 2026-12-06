use super::page_window::HistoryPage;

/// Mirrors the SQL the manager issues: newest-first window, then reversed.
fn sql_page(rows: &[i64], page: HistoryPage) -> Vec<i64> {
    let mut window: Vec<i64> = rows
        .iter()
        .rev()
        .skip(page.skip_rows as usize)
        .take(page.rows as usize)
        .copied()
        .collect();
    window.reverse();
    window
}

#[test]
fn page_window_defaults_to_the_legacy_limit() {
    let page = HistoryPage::new(None, None);
    assert_eq!(page.rows, 100);
    assert_eq!(page.skip_rows, 0);
}

#[test]
fn page_window_counts_rows_not_turns() {
    let page = HistoryPage::new(Some(10), Some(2));
    assert_eq!(page.rows, 20);
    assert_eq!(page.skip_rows, 4);
}

#[test]
fn page_window_clamps_negative_and_saturates_large_values() {
    let negative = HistoryPage::new(Some(-5), Some(-1));
    assert_eq!(negative.rows, 0);
    assert_eq!(negative.skip_rows, 0);

    let huge = HistoryPage::new(Some(i64::MAX), Some(i64::MAX));
    assert_eq!(huge.rows, i64::MAX);
    assert_eq!(huge.skip_rows, i64::MAX);
}

#[test]
fn pages_tile_a_conversation_without_duplicates_or_skips() {
    let conversation: Vec<i64> = (0..21).collect();
    let limit = Some(3);
    // Pages arrive newest-page-first; prepend each one so the walk rebuilds
    // the conversation oldest-first, which is the order it is replayed in.
    let mut seen: Vec<i64> = Vec::new();
    let mut offset = 0;

    loop {
        let page = sql_page(&conversation, HistoryPage::new(limit, Some(offset)));
        if page.is_empty() {
            break;
        }
        seen.splice(0..0, page);
        offset += 3;
    }

    assert_eq!(seen, conversation, "every row appears exactly once, in order");
}

#[test]
fn a_partial_last_page_still_boundaries_cleanly() {
    // Seven stored rows, four-row pages: the oldest page holds three rows.
    let conversation: Vec<i64> = (0..7).collect();
    let newest = sql_page(&conversation, HistoryPage::new(Some(2), None));
    let oldest = sql_page(&conversation, HistoryPage::new(Some(2), Some(2)));

    assert_eq!(newest, vec![3, 4, 5, 6]);
    assert_eq!(oldest, vec![0, 1, 2]);
    assert_eq!(
        newest.first().copied(),
        Some(oldest.last().copied().unwrap_or_default() + 1),
        "the boundary is contiguous: no row is repeated or dropped"
    );
}

#[test]
fn the_most_recent_page_is_anchored_at_the_end() {
    let conversation: Vec<i64> = (0..100).collect();
    let newest = sql_page(&conversation, HistoryPage::new(Some(5), None));
    assert_eq!(newest, vec![90, 91, 92, 93, 94, 95, 96, 97, 98, 99]);
}

#[test]
fn an_offset_past_the_start_returns_nothing() {
    let conversation: Vec<i64> = (0..4).collect();
    let past = sql_page(&conversation, HistoryPage::new(Some(5), Some(50)));
    assert!(past.is_empty());
}
