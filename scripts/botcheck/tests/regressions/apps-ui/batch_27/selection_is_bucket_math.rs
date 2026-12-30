//! Port of `botui/ui/suite/tests/issue_3477_offline.js` (#3477).

#[cfg(test)]
mod tests {
    use crate::batch_27::batch::brush_history::{
        clamp_selection, merge_history_state, merge_history_state_raw, read_history_filter,
        read_history_metrics, read_history_state, selection_state,
    };
    use crate::batch_27::batch::brush_model::{
        aggregate, baseline, bucket_value, fmt, slice, BrushRange, Bucket, SelectionState, Series,
    };
    use crate::batch_27::batch::brush_render::{
        describe, export_csv, parse_iso_ms, parse_series, records_url, render_table_text,
        DescribeOptions,
    };
    use crate::batch_27::batch::compile_regex;
    use serde_json::{json, Value};

    fn matches(source: &str, pattern: &str) -> bool {
        compile_regex(pattern).is_match(source)
    }

    fn series_fixture() -> Series {
        Series::new(
            "messages_sent",
            "messages",
            "sum",
            Some("hour"),
            Some("2026-12-14T00:00:00Z"),
            vec![
                Bucket::new("00:00", Some(10.0)),
                Bucket::new("01:00", Some(20.0)),
                Bucket::new("02:00", Some(30.0)),
                Bucket::new("03:00", Some(40.0)),
                Bucket::new("04:00", Some(50.0)),
            ],
        )
        .with_filters(&["workspace:test"])
    }

    fn zero_rate_fixture() -> Series {
        Series::new(
            "error_rate",
            "%",
            "rate",
            Some("hour"),
            Some("2026-12-14T00:00:00Z"),
            vec![
                Bucket::new("00:00", None),
                Bucket::new("01:00", Some(0.0)),
                Bucket::new("02:00", Some(100.0)),
            ],
        )
        .with_denominator(Some(0.0))
    }

    struct Panel {
        series: Series,
        selection: BrushRange,
        cursor: i64,
        ui_present: bool,
    }

    struct FakeHistory {
        state: Value,
        entries: Vec<Value>,
    }

    impl FakeHistory {
        fn push_state(&mut self, state: Value) {
            self.state = state.clone();
            self.entries.push(state);
        }

        fn replace_state(&mut self, state: Value) {
            self.state = state.clone();
            if let Some(last) = self.entries.last_mut() {
                *last = state;
            } else {
                self.entries.push(state);
            }
        }
    }

    struct BrushRuntime {
        history: FakeHistory,
        select_value: String,
        panels: Vec<Panel>,
        listeners: Vec<String>,
        restored_range: Option<String>,
        rendered: Option<BrushRange>,
    }

    impl BrushRuntime {
        fn capture(&mut self, push: bool) {
            let brushes: Vec<SelectionState> = self
                .panels
                .iter()
                .map(|panel| selection_state(&panel.series, Some(panel.selection.clone())))
                .collect();
            let state = merge_history_state(
                &self.history.state,
                Some(&self.select_value),
                &brushes,
            );
            if push {
                self.history.push_state(state);
            } else {
                self.history.replace_state(state);
            }
        }

        fn wire(&mut self) {
            self.listeners.push("popstate".to_string());
            self.listeners.push("htmx:historyRestore".to_string());
            self.listeners.push("change".to_string());
        }

        fn restore(&mut self, state: &Value, reset_missing: bool) -> bool {
            if let Some(filter) = read_history_filter(state) {
                if self.select_value != filter {
                    self.select_value = filter.clone();
                    self.restored_range = Some(filter);
                }
            }
            let mut applied = false;
            let mut rendered = None;
            for panel in &mut self.panels {
                if !panel.ui_present {
                    continue;
                }
                let saved = read_history_state(state, &panel.series.metric);
                if saved.is_none() && !reset_missing {
                    continue;
                }
                let count = panel.series.buckets.len() as i64;
                panel.selection = match saved {
                    Some(range) => clamp_selection(&panel.series, Some(range)),
                    None => BrushRange {
                        from: 0,
                        to: count - 1,
                    },
                };
                panel.cursor = panel.selection.from;
                rendered = Some(panel.selection.clone());
                applied = true;
            }
            if applied {
                self.rendered = rendered;
            }
            applied
        }

        fn popstate(&mut self, state: &Value) {
            self.restore(state, true);
        }
    }

    #[test]
    fn selection_is_bucket_math() {
        let series = series_fixture();
        assert_eq!(aggregate(&series, &slice(&series, 1, 3)), Some(90.0));
        assert_eq!(
            aggregate(&series, &slice(&series, 3, 1)),
            Some(90.0),
            "reverse drag yields the same buckets"
        );
        assert_eq!(aggregate(&series, &slice(&series, 0, 4)), Some(150.0));
    }

    #[test]
    fn summary_units_baseline_stale_and_csv() {
        let series = series_fixture();
        let refresh = parse_iso_ms("2026-12-14T05:00:00Z");
        let full = describe(
            &series,
            &DescribeOptions {
                last_refresh_ms: refresh,
                ..DescribeOptions::default()
            },
        );
        assert_eq!(full.crumbs, "All 5 intervals");
        assert!(full.meta.iter().any(|line| matches(line, "Unit: messages")));
        assert!(full.meta.iter().any(|line| matches(line, "Timezone: ")));
        assert!(full.meta.iter().any(|line| matches(line, "Refreshed ")));
        assert!(!matches(&full.meta.join(" "), "Total"));

        let partial = describe(
            &series,
            &DescribeOptions {
                from: Some(1),
                to: Some(3),
                ..DescribeOptions::default()
            },
        );
        assert_eq!(partial.crumbs, "01:00 – 03:00");
        assert!(matches(&partial.status, "90 messages"));
        assert!(matches(
            &partial.meta.join(" "),
            "Baseline: not enough earlier data"
        ));
        let with_baseline = describe(
            &series,
            &DescribeOptions {
                from: Some(3),
                to: Some(4),
                ..DescribeOptions::default()
            },
        );
        assert!(matches(
            &with_baseline.meta.join(" "),
            "Baseline: 50 messages over the previous 2 intervals"
        ));
        assert_eq!(
            baseline(&series, 3, 4),
            Some(50.0),
            "baseline uses the equally sized previous window"
        );

        let stale = describe(
            &series,
            &DescribeOptions {
                from: Some(1),
                to: Some(3),
                stale: true,
                last_refresh_ms: refresh,
            },
        );
        assert!(stale
            .meta
            .iter()
            .any(|line| matches(line, "Stale — last valid refresh at")));
        assert!(matches(&stale.status, "90 messages"));

        let csv = export_csv(&series, 1, 3);
        assert!(!csv.is_empty());
        assert_eq!(csv.split('\n').count(), 5, "header + 3 rows + total");
        assert!(matches(&csv, r#""02:00","30","messages","sum""#));
        assert!(matches(&csv, r#""total","90","messages","sum""#));

        let url = records_url(&series, 1, 3);
        assert!(matches(&url, "metric=messages_sent"));
        assert!(matches(&url, r"from=2026-12-14T01%3A00%3A00\.000Z"));
        assert!(matches(&url, r"to=2026-12-14T04%3A00%3A00\.000Z"));
    }

    #[test]
    fn zero_denominator_has_explicit_state_never_nan() {
        let series = series_fixture();
        let zero_rate = zero_rate_fixture();
        assert_eq!(aggregate(&zero_rate, &slice(&zero_rate, 0, 2)), None);
        assert_eq!(
            fmt(&zero_rate, aggregate(&zero_rate, &zero_rate.buckets)),
            "No denominator"
        );
        assert_eq!(fmt(&zero_rate, None), "No denominator");
        assert_eq!(
            fmt(&zero_rate, bucket_value(&zero_rate, &zero_rate.buckets[2])),
            "No denominator"
        );
        let rate_status = describe(
            &zero_rate,
            &DescribeOptions {
                from: Some(0),
                to: Some(2),
                ..DescribeOptions::default()
            },
        );
        assert!(matches(&rate_status.status, "(?i)no denominator"));
        assert!(!matches(&rate_status.status, "NaN"));
        assert!(!matches(&rate_status.status, r"0\s*%"));
        assert_eq!(fmt(&series, None), "—");

        let mixed = Series::new(
            "conversion_rate",
            "%",
            "rate",
            None,
            None,
            vec![
                Bucket::new("00:00", Some(50.0)).with_counts(Some(5.0), Some(10.0)),
                Bucket::new("01:00", Some(0.0)).with_counts(Some(0.0), Some(0.0)),
            ],
        );
        assert_eq!(aggregate(&mixed, &mixed.buckets), Some(50.0));
        assert_eq!(bucket_value(&mixed, &mixed.buckets[1]), None);
        assert_eq!(
            fmt(&mixed, bucket_value(&mixed, &mixed.buckets[1])),
            "No denominator"
        );

        let table = render_table_text(&zero_rate, &zero_rate.buckets);
        assert!(matches(&table, "No denominator"));
        assert!(!matches(&table, "NaN"));
        let rate_csv = export_csv(&zero_rate, 0, 2);
        assert!(matches(&rate_csv, r#""no_denominator""#));
        assert!(!matches(&rate_csv, "NaN"));

        let parsed = match parse_series(
            r#"{
              "metric": "error_rate", "unit": "%", "aggregate": "rate",
              "buckets": [{"label": "00:00", "value": 25, "numerator": 1, "denominator": 0}]
            }"#,
        ) {
            Some(parsed) => parsed,
            None => {
                assert!(false, "series parses");
                return;
            }
        };
        assert_eq!(parsed.buckets[0].denominator, Some(0.0));
        assert_eq!(aggregate(&parsed, &parsed.buckets), None);
    }

    #[test]
    fn history_state_round_trips_and_merges() {
        let series = series_fixture();
        let zero_rate = zero_rate_fixture();
        assert_eq!(
            clamp_selection(&series, Some(BrushRange { from: -5, to: 99 })),
            BrushRange { from: 0, to: 4 }
        );
        let brushed = merge_history_state(
            &json!({"htmx": true}),
            Some("7d"),
            &[
                selection_state(&series, Some(BrushRange { from: 3, to: 1 })),
                selection_state(&zero_rate, Some(BrushRange { from: 0, to: 1 })),
            ],
        );
        assert_eq!(brushed.get("htmx"), Some(&json!(true)));
        assert_eq!(
            read_history_state(&brushed, "messages_sent"),
            Some(BrushRange { from: 1, to: 3 })
        );
        assert_eq!(
            read_history_state(&brushed, "error_rate"),
            Some(BrushRange { from: 0, to: 1 })
        );
        assert_eq!(read_history_filter(&brushed), Some("7d".to_string()));
        assert_eq!(
            read_history_metrics(&brushed),
            vec!["error_rate".to_string(), "messages_sent".to_string()]
        );
        assert_eq!(read_history_state(&json!({}), "messages_sent"), None);
        assert_eq!(read_history_state(&brushed, "missing"), None);
        let next_entry = merge_history_state(
            &brushed,
            Some("24h"),
            &[selection_state(&series, Some(BrushRange { from: 0, to: 2 }))],
        );
        assert_eq!(
            read_history_state(&next_entry, "messages_sent"),
            Some(BrushRange { from: 0, to: 2 })
        );
        assert_eq!(
            read_history_state(&next_entry, "error_rate"),
            Some(BrushRange { from: 0, to: 1 })
        );
        assert_eq!(read_history_filter(&next_entry), Some("24h".to_string()));
        let malformed = merge_history_state_raw(
            &json!({}),
            Some("1h"),
            &[json!({"metric": "x", "from": "no", "to": 2})],
        );
        assert_eq!(read_history_state(&malformed, "x"), None);
    }

    #[test]
    fn history_wiring_capture_and_popstate_runtime() {
        let series = series_fixture();
        let mut runtime = BrushRuntime {
            history: FakeHistory {
                state: json!({"htmx": true}),
                entries: Vec::new(),
            },
            select_value: "7d".to_string(),
            panels: vec![Panel {
                series: series.clone(),
                selection: BrushRange { from: 0, to: 4 },
                cursor: 0,
                ui_present: true,
            }],
            listeners: Vec::new(),
            restored_range: None,
            rendered: None,
        };
        runtime.capture(true);
        assert_eq!(runtime.history.entries.len(), 1);
        assert_eq!(
            read_history_filter(&runtime.history.state),
            Some("7d".to_string())
        );
        assert_eq!(
            read_history_state(&runtime.history.state, "messages_sent"),
            Some(BrushRange { from: 0, to: 4 })
        );

        runtime.panels[0].selection = BrushRange { from: 2, to: 4 };
        runtime.select_value = "24h".to_string();
        runtime.capture(true);
        assert_eq!(runtime.history.entries.len(), 2);
        assert_eq!(
            read_history_filter(&runtime.history.state),
            Some("24h".to_string())
        );

        let first_entry = runtime.history.entries[0].clone();
        runtime.wire();
        assert!(runtime.listeners.iter().any(|name| name == "popstate"));
        runtime.popstate(&first_entry);
        assert_eq!(runtime.rendered, Some(BrushRange { from: 0, to: 4 }));
        assert_eq!(runtime.select_value, "7d");
        assert_eq!(runtime.restored_range, Some("7d".to_string()));

        runtime.rendered = None;
        runtime.restore(&json!({"htmx": true}), true);
        assert_eq!(runtime.rendered, Some(BrushRange { from: 0, to: 4 }));
    }

}
