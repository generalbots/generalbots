//! Pure-Rust mirror of the chat-mobile DOM virtualizer used by the Node `vm`
//! tests in botui/ui/suite/tests/webtest-ui-chat-mobile/. The GChatVirtual
//! model in chat/messages/15_virtualize.js is ported here with placeholder
//! slots, pinned/streaming live windows, anchor compensation and registration.

use super::chat_mobile_harness::{
    Engine, Message, Slot, BUFFER, CLIENT_HEIGHT, ENABLE_AT, GAP, MAX_LIVE, WINDOW,
};

impl Engine {
    fn slot_height(&self, slot: &Slot) -> i64 {
        match slot {
            Slot::Message(id) => match self.message(id) {
                Some(m) if m.live && m.connected => {
                    if m.offset_height > 0 { m.offset_height } else { m.h }
                }
                Some(m) => m.h,
                None => 0,
            },
            Slot::Placeholder { height, .. } => *height,
        }
    }

    pub fn scroll_height(&self) -> i64 {
        self.container
            .iter()
            .map(|slot| self.slot_height(slot) + GAP)
            .sum()
    }

    pub fn height_at(&self, index: usize) -> i64 {
        match self.container.get(index) {
            Some(slot) => self.slot_height(slot),
            None => 0,
        }
    }

    fn is_pinned(&self, id: &str) -> bool {
        match self.message(id) {
            Some(m) => {
                if m.pinned || m.id.starts_with("streaming-") {
                    return true;
                }
                match &self.streaming_message_id {
                    Some(sid) => sid == &m.id,
                    None => false,
                }
            }
            None => false,
        }
    }

    pub fn register_all(&mut self) {
        self.enabled = false;
        self.order.clear();
        let ids: Vec<String> = self
            .container
            .iter()
            .filter_map(|slot| match slot {
                Slot::Message(id) => Some(id.clone()),
                _ => None,
            })
            .collect();
        for id in &ids {
            if let Some(m) = self.message_mut(id) {
                m.live = true;
                m.connected = true;
            }
        }
        self.order = ids;
        self.container = self
            .order
            .iter()
            .map(|id| Slot::Message(id.clone()))
            .collect();
    }

    pub fn append_message(&mut self, id: &str, kind: &str, height: i64) {
        self.messages.push(Message {
            id: id.to_string(),
            kind: kind.to_string(),
            h: height,
            offset_height: height,
            live: true,
            connected: true,
            pinned: false,
            content: String::new(),
            aria_hidden: false,
            aria_busy: false,
        });
        self.container.push(Slot::Message(id.to_string()));
    }

    pub fn remove_container_front(&mut self, count: usize) {
        let limit = count.min(self.container.len());
        for i in 0..limit {
            if let Some(Slot::Message(id)) = self.container.get(i).cloned() {
                if let Some(m) = self.message_mut(&id) {
                    m.connected = false;
                    m.live = false;
                }
            }
        }
        if limit < self.container.len() {
            self.container.drain(0..limit);
        } else {
            self.container.clear();
        }
    }

    pub fn maybe_enable(&mut self) {
        if self.enabled || self.order.len() < ENABLE_AT || self.suppress_persist {
            return;
        }
        self.enabled = true;
    }

    fn find_range(&self) -> (usize, usize) {
        let n = self.order.len();
        let view_top = self.scroll_top;
        let view_bottom = view_top + self.client_height;
        let mut acc = 0;
        let mut start = 0;
        let mut end = n;
        let mut found = false;
        for i in 0..n {
            let h = match self.order.get(i).and_then(|id| self.message(id)) {
                Some(m) => m.h + GAP,
                None => 48 + GAP,
            };
            let top = acc;
            let bottom = acc + h;
            if !found && bottom >= view_top - 80 {
                start = i;
                found = true;
            }
            if found && top > view_bottom + 80 {
                end = i;
                break;
            }
            acc = bottom;
        }
        start = start.saturating_sub(BUFFER);
        end = (end + BUFFER).min(n);
        if end - start > MAX_LIVE {
            let dist_bottom = self.scroll_height() - self.scroll_top - self.client_height;
            if dist_bottom < 300 {
                start = end.saturating_sub(MAX_LIVE);
            } else {
                end = (start + MAX_LIVE).min(n);
            }
        }
        let dist = self.scroll_height() - self.scroll_top - self.client_height;
        if dist < 300 {
            start = n.saturating_sub(WINDOW + BUFFER);
            end = n;
        }
        (start.min(end), end)
    }

    fn materialize_range(&mut self, start: usize, end: usize) {
        let n = self.order.len();
        for i in 0..n {
            let id = match self.order.get(i).cloned() {
                Some(id) => id,
                None => continue,
            };
            let want_live = (i >= start && i < end) || self.is_pinned(&id);
            let (live, connected, offset) = match self.message(&id) {
                Some(m) => (m.live, m.connected, m.offset_height),
                None => continue,
            };
            if want_live {
                if !live {
                    if let Some(m) = self.message_mut(&id) {
                        m.live = true;
                        m.connected = true;
                    }
                    if let Some(slot) = self.container.get_mut(i) {
                        *slot = Slot::Message(id);
                    }
                } else if !connected {
                    if let Some(m) = self.message_mut(&id) {
                        m.live = false;
                        m.connected = false;
                    }
                }
            } else if live {
                if connected {
                    let h = if offset > 0 {
                        offset
                    } else {
                        match self.message(&id) {
                            Some(m) => m.h,
                            None => 48,
                        }
                    };
                    if let Some(m) = self.message_mut(&id) {
                        m.h = h;
                        m.live = false;
                        m.connected = false;
                    }
                    if let Some(slot) = self.container.get_mut(i) {
                        *slot = Slot::Placeholder { index: i, height: h };
                    }
                } else if let Some(m) = self.message_mut(&id) {
                    m.live = false;
                }
            } else {
                let hh = match self.message(&id) {
                    Some(m) if m.h > 0 => m.h,
                    _ => 48,
                };
                if let Some(Slot::Placeholder { height, .. }) = self.container.get_mut(i) {
                    if *height != hh {
                        *height = hh;
                    }
                }
            }
        }
    }

    pub fn force_update(&mut self) {
        if !self.enabled {
            return;
        }
        let n = self.order.len();
        if n < ENABLE_AT {
            self.materialize_range(0, n);
            self.enabled = false;
            return;
        }
        for id in self.order.clone() {
            if let Some(m) = self.message_mut(&id) {
                if m.live && m.connected && m.offset_height > 0 {
                    m.h = m.offset_height;
                }
            }
        }
        let (start, end) = self.find_range();
        let container_top = 100;
        let mut anchor: Option<(String, i64)> = None;
        let mut acc = 0;
        for i in 0..n {
            let id = match self.order.get(i).cloned() {
                Some(id) => id,
                None => continue,
            };
            let (live, connected, h) = match self.message(&id) {
                Some(m) => (m.live, m.connected, m.h),
                None => continue,
            };
            if live && connected {
                let top = container_top - self.scroll_top + acc;
                if top + h > container_top + 1 {
                    anchor = Some((id, top));
                    break;
                }
            }
            acc += h + GAP;
        }
        self.materialize_range(start, end);
        if let Some((anchor_id, anchor_top)) = anchor {
            let still_live = match self.message(&anchor_id) {
                Some(m) => m.live && m.connected,
                None => false,
            };
            if still_live {
                let mut acc2 = 0;
                let mut new_top: Option<i64> = None;
                for i in 0..n {
                    let id = match self.order.get(i).cloned() {
                        Some(id) => id,
                        None => continue,
                    };
                    if id == anchor_id {
                        new_top = Some(container_top - self.scroll_top + acc2);
                        break;
                    }
                    let h = match self.container.get(i) {
                        Some(slot) => self.slot_height(slot),
                        None => 0,
                    };
                    acc2 += h + GAP;
                }
                if let Some(nt) = new_top {
                    let delta = nt - anchor_top;
                    if delta.abs() > 1 && delta.abs() < self.client_height {
                        self.scroll_top += delta;
                    }
                }
            }
        }
    }

    pub fn ensure_visible(&mut self, id: &str) {
        if !self.enabled {
            return;
        }
        let index = match self.order.iter().position(|x| x == id) {
            Some(i) => i,
            None => return,
        };
        let live = match self.message(id) {
            Some(m) => m.live,
            None => false,
        };
        if !live {
            let start = index.saturating_sub(BUFFER);
            let end = (index + BUFFER + 1).min(self.order.len());
            self.materialize_range(start, end);
        }
    }

    pub fn ensure_by_id(&mut self, id: &str) -> Option<String> {
        if id.is_empty() {
            return None;
        }
        if self.dom_connected_by_id(id).is_some() {
            return Some(id.to_string());
        }
        if !self.order.iter().any(|x| x == id) {
            return None;
        }
        self.ensure_visible(id);
        match self.dom_connected_by_id(id) {
            Some(_) => Some(id.to_string()),
            None => None,
        }
    }

    pub fn remove_message(&mut self, id: &str) {
        if let Some(pos) = self.order.iter().position(|x| x == id) {
            self.order.remove(pos);
            if pos < self.container.len() {
                self.container.remove(pos);
            }
        }
        if let Some(m) = self.message_mut(id) {
            m.live = false;
            m.connected = false;
        }
    }

    pub fn clear(&mut self) {
        if self.enabled {
            let n = self.order.len();
            self.materialize_range(0, n);
        }
        self.enabled = false;
        self.order.clear();
    }

    pub fn after_history_render(&mut self) {
        self.register_all();
        if self.order.len() >= ENABLE_AT {
            self.enabled = true;
        }
    }

    pub fn register_child_under_append_target(&mut self, parent_tag: &str) -> bool {
        self.append_target.as_deref() != Some(parent_tag)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn count(&self) -> usize {
        self.order.len()
    }

    pub fn live_count(&self) -> usize {
        self.order
            .iter()
            .filter(|id| match self.message(id) {
                Some(m) => m.live,
                None => false,
            })
            .count()
    }

    pub fn placeholder_slots(&self) -> Vec<(usize, i64)> {
        let mut out = Vec::new();
        for slot in &self.container {
            if let Slot::Placeholder { index, height } = slot {
                out.push((*index, *height));
            }
        }
        out
    }

    pub fn dom_message_slots(&self) -> usize {
        self.container
            .iter()
            .filter(|slot| matches!(slot, Slot::Message(_)))
            .count()
    }

    pub fn set_offset_height(&mut self, id: &str, height: i64) {
        if let Some(m) = self.message_mut(id) {
            m.offset_height = height;
        }
    }

    pub fn set_pinned(&mut self, id: &str) {
        if let Some(m) = self.message_mut(id) {
            m.pinned = true;
        }
    }

    pub fn rename_message(&mut self, old: &str, new: &str) {
        for m in &mut self.messages {
            if m.id.as_str() == old {
                m.id = new.to_string();
            }
        }
        for item in &mut self.order {
            if item.as_str() == old {
                *item = new.to_string();
            }
        }
        for slot in &mut self.container {
            if let Slot::Message(id) = slot {
                if id.as_str() == old {
                    *id = new.to_string();
                }
            }
        }
    }
}

#[test]
fn dom_fixture_matches_chat_mobile_stub_contract() {
    let src = super::support::suite("tests/webtest-ui-chat-mobile/05_dom.js");
    for needle in [
        "function makeMessage(engine, index, height, kind) {",
        "messages.clientHeight = 800;",
        "function buildDom(engine) {",
        "function fresh() {",
    ] {
        super::support::require_text(&src, needle, "05_dom fixture contract");
    }
    let engine = Engine::transcript(2, 60);
    assert_eq!(engine.client_height, 800);
    assert_eq!(engine.scroll_height(), 2 * (60 + GAP));
    let kinds: Vec<&str> = engine.messages.iter().map(|m| m.kind.as_str()).collect();
    assert_eq!(kinds, vec!["user", "bot"]);
}
