#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Reply,
    Ask,
    Copy,
    Edit,
    Regenerate,
    Delete,
}

const ACTIONS: [Action; 6] = [
    Action::Reply,
    Action::Ask,
    Action::Copy,
    Action::Edit,
    Action::Regenerate,
    Action::Delete,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    None,
    Body,
    Composer,
    Action { message_id: String, action: Action },
}

#[derive(Clone, Debug)]
pub(crate) struct ActionButton {
    pub(crate) action: Action,
    pub(crate) node_id: u64,
    pub(crate) connected: bool,
    pub(crate) copied: bool,
    pub(crate) aria_label: String,
    pub(crate) title: String,
}

impl ActionButton {
    pub(crate) fn new(action: Action, node_id: u64) -> Self {
        let label = match action {
            Action::Copy => "Copy",
            Action::Edit => "Edit",
            Action::Regenerate => "Regenerate",
            Action::Reply => "Reply",
            Action::Ask => "Ask about this",
            Action::Delete => "Delete",
        };
        Self {
            action,
            node_id,
            connected: true,
            copied: false,
            aria_label: label.to_string(),
            title: label.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StreamMessage {
    pub(crate) id: String,
    pub(crate) streaming: bool,
    pub(crate) content: String,
    pub(crate) bar_id: u64,
    pub(crate) bar_is_last: bool,
    pub(crate) actions_open: bool,
    pub(crate) buttons: Vec<ActionButton>,
}

pub(crate) struct StreamView {
    pub(crate) messages: Vec<StreamMessage>,
    pub(crate) focus: Focus,
    pub(crate) next_id: u64,
    pub(crate) saved_text: String,
    pub(crate) announcements: Vec<String>,
    pub(crate) timers: Vec<(String, Action)>,
}

impl StreamView {
    pub(crate) fn new() -> Self {
        Self {
            messages: Vec::new(),
            focus: Focus::None,
            next_id: 1,
            saved_text: String::new(),
            announcements: Vec::new(),
            timers: Vec::new(),
        }
    }

    pub(crate) fn alloc(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub(crate) fn build_message(&mut self, id: &str, streaming: bool, content: &str) -> String {
        let bar_id = self.alloc();
        let mut buttons = Vec::new();
        for action in ACTIONS {
            let node_id = self.alloc();
            buttons.push(ActionButton::new(action, node_id));
        }
        self.messages.push(StreamMessage {
            id: id.to_string(),
            streaming,
            content: content.to_string(),
            bar_id,
            bar_is_last: true,
            actions_open: false,
            buttons,
        });
        id.to_string()
    }

    pub(crate) fn start_streaming(&mut self, text: &str) -> String {
        self.build_message("streaming-3859", true, text)
    }

    pub(crate) fn update(&mut self, text: &str) {
        if let Some(message) = self.messages.iter_mut().find(|message| message.streaming) {
            message.content = text.to_string();
            message.bar_is_last = true;
        }
    }

    pub(crate) fn index_of(&self, id: &str) -> Option<usize> {
        self.messages.iter().position(|message| message.id == id)
    }

    pub(crate) fn action_count(&self, id: &str) -> usize {
        self.index_of(id)
            .map(|index| self.messages[index].buttons.len())
            .unwrap_or(0)
    }

    pub(crate) fn button_node_id(&self, id: &str, action: Action) -> Option<u64> {
        let index = self.index_of(id)?;
        self.messages[index]
            .buttons
            .iter()
            .find(|button| button.action == action)
            .map(|button| button.node_id)
    }

    pub(crate) fn button(&self, id: &str, action: Action) -> Option<&ActionButton> {
        let index = self.index_of(id)?;
        self.messages[index]
            .buttons
            .iter()
            .find(|button| button.action == action)
    }

    pub(crate) fn bar_node_id(&self, id: &str) -> Option<u64> {
        self.index_of(id).map(|index| self.messages[index].bar_id)
    }

    pub(crate) fn focus_action(&mut self, id: &str, action: Action) {
        if let Some(index) = self.index_of(id) {
            self.messages[index].actions_open = true;
            self.focus = Focus::Action {
                message_id: id.to_string(),
                action,
            };
        }
    }

    pub(crate) fn click_copy(&mut self, id: &str) {
        let content = match self.index_of(id) {
            Some(index) => self.messages[index].content.clone(),
            None => return,
        };
        if let Some(index) = self.index_of(id) {
            if let Some(button) = self.messages[index]
                .buttons
                .iter_mut()
                .find(|button| button.action == Action::Copy)
            {
                button.copied = true;
                button.aria_label = "Copied".to_string();
                button.title = "Copied".to_string();
            }
        }
        self.saved_text = content;
        self.announcements.push("Message copied".to_string());
        self.timers.push((id.to_string(), Action::Copy));
    }

    pub(crate) fn run_timers(&mut self) {
        let timers = std::mem::take(&mut self.timers);
        for (id, action) in timers {
            if let Some(index) = self.index_of(&id) {
                if let Some(button) = self.messages[index]
                    .buttons
                    .iter_mut()
                    .find(|button| button.action == action)
                {
                    button.copied = false;
                    button.aria_label = "Copy".to_string();
                    button.title = "Copy".to_string();
                }
            }
        }
    }

    pub(crate) fn focused_action(&self) -> Option<Action> {
        match &self.focus {
            Focus::Action { message_id, action } if message_id.starts_with("streaming-") => {
                Some(*action)
            }
            _ => None,
        }
    }

    pub(crate) fn process_complete(&mut self, data_content: &str, is_complete: bool) {
        if !is_complete {
            return;
        }
        let focused = self.focused_action();
        let final_content = self
            .messages
            .iter()
            .find(|message| message.streaming)
            .map(|message| message.content.clone())
            .filter(|content| !content.trim().is_empty())
            .unwrap_or_else(|| data_content.to_string());
        self.messages.retain(|message| !message.streaming);
        let settled_id = self.build_message("settled-3859", false, &final_content);
        if let Some(action) = focused {
            self.focus_action(&settled_id, action);
        }
    }

    pub(crate) fn blur_action(&mut self, id: &str) {
        if let Some(index) = self.index_of(id) {
            self.messages[index].actions_open = false;
        }
        self.focus = Focus::Body;
    }

    pub(crate) fn actions_open(&self, id: &str) -> bool {
        self.index_of(id)
            .map(|index| self.messages[index].actions_open)
            .unwrap_or(false)
    }
}

