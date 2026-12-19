//! Pure-Rust mirror of chat persistence and streaming glue exercised by the
//! chat-mobile regression suite (20_persist.js + 70_stream.js fragments).

use super::chat_mobile_harness::{Engine, HistoryEntry};

impl Engine {
    pub fn persist_local_message(&mut self, sender: &str, content: &str) {
        let key = format!("gb_chat_history_{}", self.session_id);
        let entry = HistoryEntry {
            sender: sender.to_string(),
            content: content.to_string(),
            ts: self.now,
        };
        let history = self.store.entry(key).or_default();
        history.push(entry);
        if history.len() > 500 {
            let overflow = history.len() - 500;
            history.drain(0..overflow);
        }
    }

    pub fn load_local_history(&self) -> Vec<HistoryEntry> {
        let key = format!("gb_chat_history_{}", self.session_id);
        match self.store.get(&key) {
            Some(history) => history.clone(),
            None => Vec::new(),
        }
    }

    pub fn list_local_sessions(&self) -> usize {
        self.store
            .iter()
            .filter(|(key, history)| {
                key.starts_with("gb_chat_history_") && !history.is_empty()
            })
            .count()
    }

    pub fn update_streaming(&mut self, content: &str) {
        let sid = match &self.streaming_message_id {
            Some(value) => value.clone(),
            None => return,
        };
        let target = if self.dom_connected_by_id(&sid).is_some() {
            Some(sid.clone())
        } else {
            self.ensure_by_id(&sid)
        };
        let id = match target {
            Some(id) => id,
            None => return,
        };
        if let Some(m) = self.message_mut(&id) {
            m.content = content.to_string();
            m.aria_hidden = true;
            m.aria_busy = true;
        }
        self.chat_busy = true;
        if self.is_user_at_bottom {
            self.scroll_top = self.scroll_height();
        }
    }

    pub fn finalize_streaming(&mut self) {
        let sid = match &self.streaming_message_id {
            Some(value) => value.clone(),
            None => String::new(),
        };
        if !sid.is_empty() {
            let target = if self.dom_connected_by_id(&sid).is_some() {
                Some(sid.clone())
            } else {
                self.ensure_by_id(&sid)
            };
            if let Some(id) = target {
                self.remove_message(&id);
            } else if self.order.iter().any(|x| x == &sid) {
                self.remove_message(&sid);
            }
        }
        self.chat_busy = false;
        self.streaming_message_id = None;
        self.current_streaming_content.clear();
        self.current_reasoning.clear();
        self.streaming_buffer.clear();
    }
}
