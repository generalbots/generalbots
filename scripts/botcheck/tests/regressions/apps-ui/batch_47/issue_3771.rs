//! Port of `botui/ui/suite/tests/issue_3771_project_progress_offline.js` (#3771).

#[cfg(test)]
mod tests {
    use crate::apps_ui::batch_47::folder_impl_src::batch::common::read_repo;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ProgressMode {
        Ok,
        Http503,
        Offline,
    }

    struct ProjectProgress {
        server_pct: u32,
        current_pct: u32,
        mode: ProgressMode,
        tasks_gets: usize,
        puts: Vec<u32>,
        alerts: Vec<String>,
        slider_value: String,
        slider_disabled: bool,
        slider_task_id: String,
        label: String,
        value_text: String,
        feedback_text: String,
        feedback_tone: String,
        retry: Option<(String, u32)>,
        panel_task_id: String,
    }

    impl ProjectProgress {
        fn open(initial: u32) -> Self {
            let mut model = Self {
                server_pct: initial,
                current_pct: initial,
                mode: ProgressMode::Ok,
                tasks_gets: 1,
                puts: Vec::new(),
                alerts: Vec::new(),
                slider_value: String::new(),
                slider_disabled: false,
                slider_task_id: "pt-1".to_string(),
                label: String::new(),
                value_text: String::new(),
                feedback_text: String::new(),
                feedback_tone: String::new(),
                retry: None,
                panel_task_id: "pt-1".to_string(),
            };
            model.show_task_detail(initial);
            model
        }

        fn show_task_detail(&mut self, pct: u32) {
            self.slider_value = pct.to_string();
            self.slider_disabled = false;
            self.label = format!("{pct}%");
            self.value_text = format!("{pct}%");
            self.feedback_text.clear();
            self.feedback_tone.clear();
            self.retry = None;
        }

        fn set_slider(&mut self, pct: u32) {
            self.slider_value = pct.to_string();
            self.label = format!("{pct}%");
            self.value_text = format!("{pct}%");
        }

        fn set_feedback(&mut self, text: String, tone: &str, retry: Option<u32>) {
            self.feedback_text = text;
            self.feedback_tone = tone.to_string();
            self.retry = retry.map(|pct| ("Retry".to_string(), pct));
        }

        fn update(&mut self, requested_raw: &str) {
            let Ok(mut requested) = requested_raw.parse::<i32>() else {
                return;
            };
            requested = requested.clamp(0, 100);
            let requested = requested as u32;
            self.set_slider(requested);
            self.set_feedback(format!("Saving {requested}%…"), "info", None);
            self.puts.push(requested);
            match self.mode {
                ProgressMode::Ok => {
                    self.server_pct = requested;
                    self.current_pct = requested;
                    self.set_slider(requested);
                    self.set_feedback(format!("Progress saved: {requested}%."), "success", None);
                    self.tasks_gets += 1;
                }
                ProgressMode::Http503 | ProgressMode::Offline => {
                    let reason = match self.mode {
                        ProgressMode::Http503 => "HTTP 503",
                        ProgressMode::Offline => "network interruption",
                        ProgressMode::Ok => unreachable!(),
                    };
                    let confirmed = self.current_pct;
                    self.set_slider(confirmed);
                    self.set_feedback(
                        format!(
                            "Could not save progress: {reason}. The task is still at {confirmed}%."
                        ),
                        "error",
                        Some(requested),
                    );
                }
            }
        }

        fn click_retry(&mut self) {
            if let Some((label, pct)) = self.retry.take() {
                assert_eq!(label, "Retry");
                self.update(&pct.to_string());
            }
        }
    }

    #[test]
    fn progress_revert_retry_and_later_rejection() {
        let mut model = ProjectProgress::open(20);

        // Opening the detail shows the confirmed 20%.
        assert_eq!(model.slider_value, "20");
        assert!(!model.slider_disabled);
        assert_eq!(model.slider_task_id, "pt-1");
        assert_eq!(model.label, "20%");
        assert_eq!(model.value_text, "20%");
        assert_eq!(model.panel_task_id, "pt-1");

        // A 503 restores the confirmed 20% and offers Retry.
        model.mode = ProgressMode::Http503;
        model.slider_value = "70".to_string();
        model.update("70");
        assert_eq!(model.puts, vec![70]);
        assert_eq!(model.slider_value, "20");
        assert_eq!(model.label, "20%");
        assert_eq!(model.value_text, "20%");
        assert_eq!(model.feedback_tone, "error");
        assert!(model.feedback_text.contains("Could not save progress"));
        assert!(model.feedback_text.contains("20%"));
        assert_eq!(model.retry.as_ref().map(|(label, _)| label.as_str()), Some("Retry"));
        assert!(!model.slider_disabled, "slider stays editable");
        assert_eq!(model.server_pct, 20);
        assert_eq!(model.current_pct, 20);
        assert!(model.alerts.is_empty());

        // Retry persists 70% and reloads the project.
        model.mode = ProgressMode::Ok;
        model.click_retry();
        assert_eq!(model.puts, vec![70, 70]);
        assert_eq!(model.slider_value, "70");
        assert_eq!(model.label, "70%");
        assert_eq!(model.value_text, "70%");
        assert_eq!(model.feedback_tone, "success");
        assert!(model.feedback_text.contains("Progress saved"));
        assert!(model.retry.is_none());
        assert_eq!(model.server_pct, 70);
        assert_eq!(model.current_pct, 70);
        assert!(model.tasks_gets >= 2, "success reloads the task list");

        // A network rejection after success restores the new confirmed 70%.
        model.mode = ProgressMode::Offline;
        model.slider_value = "80".to_string();
        model.update("80");
        assert_eq!(model.puts, vec![70, 70, 80]);
        assert_eq!(model.slider_value, "70");
        assert_eq!(model.label, "70%");
        assert_eq!(model.feedback_tone, "error");
        assert!(model.feedback_text.contains("network interruption"));
        assert!(model.retry.is_some(), "Retry is offered again");
        assert_eq!(model.server_pct, 70);
        assert_eq!(model.current_pct, 70);
    }

    #[test]
    fn progress_source_contract() {
        let source = read_repo("botui/ui/suite/project/project-import.js");
        for needle in [
            "function confirmedTaskProgress(taskId)",
            "function setTaskProgressFeedback(taskId, message, tone, retryPct)",
            "function setTaskProgressSlider(taskId, pct)",
            "function commitTaskProgress(taskId, pct)",
            "async function updateTaskProgress(taskId, pct)",
            "fetch(`/api/tasks/${taskId}/progress`",
            "method: 'PUT'",
            "projectMutationBody({ percent_complete: requested })",
            "body: JSON.stringify(body)",
            "if (taskProgressEditSeq[String(taskId)] !== seq) return;",
            "throw new Error('HTTP ' + resp.status);",
            "throw new Error(projectConflictMessage(data));",
            "commitTaskProgress(taskId, requested);",
            "loadProjectData(currentProjectId);",
            "'Progress saved: ' + requested + '%.'",
            "'Could not save progress: ' + reason + '. The task is still at ' + confirmed + '%.'",
            "retry.addEventListener('click', function () {",
            "updateTaskProgress(taskId, retryPct);",
        ] {
            assert!(source.contains(needle), "missing project-import contract: {needle}");
        }

        let markup = read_repo("botui/ui/suite/project/project-state_a.js");
        for needle in [
            "id=\"td-progress-input\"",
            "id=\"td-progress-label\"",
            "id=\"td-progress-val\"",
            "id=\"td-progress-feedback\"",
            "data-task-id=\"${taskId}\"",
            "onchange=\"updateTaskProgress('${taskId}', this.value)\"",
        ] {
            assert!(markup.contains(needle), "missing task detail markup: {needle}");
        }
    }
}
