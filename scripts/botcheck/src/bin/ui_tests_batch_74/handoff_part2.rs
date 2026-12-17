use super::*;
use serde_json::{json, Value};
use std::collections::HashMap;

impl HandoffHarness {
    pub(super) fn append_timeline(&mut self, transfer: &TransferEvent) {
        let item = match &self.state_current {
            Some(row) => row,
            None => return,
        };
        if transfer.queue_id != item.id {
            return;
        }
        if self
            .thread_events
            .iter()
            .any(|event| event.key == transfer.key)
        {
            return;
        }
        let reason_part = if transfer.reason.is_empty() {
            String::new()
        } else {
            format!(" · {}", transfer.reason)
        };
        let text = format!(
            "Transfer event Accepted · {} · {}{} {}",
            if transfer.agent_name.is_empty() {
                "—".to_string()
            } else {
                transfer.agent_name.clone()
            },
            transfer.channel,
            reason_part,
            time_label(&transfer.created_at)
        );
        self.thread_events.push(ThreadEvent {
            key: transfer.key.clone(),
            text,
        });
    }

    pub(super) fn append_last_transfer(&mut self, id: &str) {
        let transfer = match self.events.get(id) {
            Some(event) => event.clone(),
            None => return,
        };
        if transfer.queue_id != id {
            return;
        }
        self.append_timeline(&transfer);
    }

    pub fn open_conversation(&mut self, id: &str) {
        self.state_current = self
            .state_queue
            .iter()
            .find(|row| row.id == id)
            .cloned();
        self.thread_events.clear();
    }

    pub fn append_conversation_events(&mut self, events: &[TransferEventInput]) {
        for event in events {
            if event.kind != "transferred" {
                continue;
            }
            let current = match &self.state_current {
                Some(row) => row.clone(),
                None => continue,
            };
            let transfer = TransferEvent {
                key: event.id.clone(),
                queue_id: current.id.clone(),
                agent_name: event.payload_agent_name.clone(),
                channel: current.channel.clone(),
                reason: event.payload_reason.clone(),
                created_at: event.created_at.clone(),
            };
            self.append_timeline(&transfer);
        }
        if let Some(current) = self.state_current.clone() {
            self.append_last_transfer(&current.id);
        }
    }

    pub(super) fn adopt_queue_entry(&mut self, entry: QueueRow) {
        if let Some(index) = self
            .state_queue
            .iter()
            .position(|row| row.id == entry.id)
        {
            self.state_queue[index] = entry.clone();
        } else {
            self.state_queue.insert(0, entry.clone());
        }
        let matches_current = self
            .state_current
            .as_ref()
            .map(|row| row.id == entry.id)
            .unwrap_or(false);
        if matches_current {
            self.state_current = Some(entry);
        }
    }

    pub(super) fn refresh_owner(&mut self, id: &str) {
        self.load_queue_calls += 1;
        self.load_agents_calls += 1;
        let latest = self
            .state_queue
            .iter()
            .find(|row| row.id == id)
            .cloned();
        if let Some(latest) = latest {
            let matches_current = self
                .state_current
                .as_ref()
                .map(|row| row.id == id)
                .unwrap_or(false);
            if matches_current {
                self.state_current = Some(latest);
            }
        }
    }

    pub fn complete_success(&mut self, index: usize, result: TransferSuccess) {
        let call = match self.calls.get(index).cloned() {
            Some(value) => value,
            None => return,
        };
        if call.dialog_scope == self.workspace_identity() {
            if let Some(event) = result.event {
                let last = TransferEvent {
                    key: event.id,
                    queue_id: call.id.clone(),
                    agent_name: if event.payload_agent_name.is_empty() {
                        call.agent_name.clone()
                    } else {
                        event.payload_agent_name
                    },
                    channel: call.item_channel.clone(),
                    reason: call.reason_text.clone(),
                    created_at: event.created_at,
                };
                self.events.insert(call.id.clone(), last.clone());
                self.append_timeline(&last);
            }
            let updated = result.queue;
            if let Some(entry) = updated.clone() {
                self.adopt_queue_entry(entry);
            }
            let owns_dialog = self
                .active
                .as_ref()
                .map(|dialog| dialog.token == call.dialog_token)
                .unwrap_or(false);
            let sent_matches = self
                .drafts
                .get(&call.id)
                .map(|entry| entry.token == call.sent_token)
                .unwrap_or(false);
            if sent_matches {
                self.drafts.remove(&call.id);
            }
            if owns_dialog {
                self.state_data = "accepted".to_string();
                self.close_transfer_modal(false);
            }
            let label = if call.item_user_name.is_empty() {
                call.id.clone()
            } else {
                call.item_user_name.clone()
            };
            let _ = format!("{label} transferred to {}.", call.agent_name);
            if updated.is_none() {
                self.refresh_owner(&call.id);
            }
        }
        if self
            .pending
            .get(&call.id)
            .map(|dialog| dialog.token == call.dialog_token)
            .unwrap_or(false)
        {
            self.pending.remove(&call.id);
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.id == call.id)
                .unwrap_or(false);
            if active_matches {
                self.confirm_disabled = false;
            }
        }
    }

    pub fn fail_transfer(&mut self, index: usize, status: Option<u16>, message: &str) {
        let call = match self.calls.get(index).cloned() {
            Some(value) => value,
            None => return,
        };
        if call.dialog_scope == self.workspace_identity() {
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.token == call.dialog_token)
                .unwrap_or(false);
            if active_matches {
                self.state_data = "proposed".to_string();
                self.status_text = if status == Some(409) {
                    "The recipient became unavailable. The draft and original owner are unchanged."
                        .to_string()
                } else {
                    format!("Transfer failed: {message}")
                };
                self.active_element = "transfer-preview-status".to_string();
            }
            if status == Some(409) {
                self.refresh_owner(&call.id);
            }
        }
        if self
            .pending
            .get(&call.id)
            .map(|dialog| dialog.token == call.dialog_token)
            .unwrap_or(false)
        {
            self.pending.remove(&call.id);
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.id == call.id)
                .unwrap_or(false);
            if active_matches {
                self.confirm_disabled = false;
            }
        }
    }
}
