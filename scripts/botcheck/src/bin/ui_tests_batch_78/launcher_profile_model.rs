#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct User {
    pub display_name: String,
    pub first_name: String,
    pub last_name: String,
    pub name: String,
    pub username: String,
    pub email: String,
}

impl User {
    pub fn display_name(name: &str) -> Self {
        Self {
            display_name: name.to_string(),
            ..Self::default()
        }
    }

    pub fn email(email: &str) -> Self {
        Self {
            email: email.to_string(),
            ..Self::default()
        }
    }

    pub fn username(username: &str) -> Self {
        Self {
            username: username.to_string(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub initials: String,
    pub email: String,
    pub resolved: bool,
}

pub fn text(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::new();
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

fn first_grapheme(word: &str) -> String {
    match word.chars().next() {
        Some(ch) => ch.to_string(),
        None => String::new(),
    }
}

pub fn initials_of(value: &str) -> String {
    let collapsed = text(value);
    let words: Vec<&str> = collapsed.split(' ').filter(|part| !part.is_empty()).collect();
    if words.is_empty() {
        return String::new();
    }
    let first = first_grapheme(words[0]);
    let last = if words.len() > 1 {
        first_grapheme(words[words.len() - 1])
    } else {
        String::new()
    };
    format!("{first}{last}").to_uppercase()
}

pub fn humanize(value: &str) -> String {
    text(value)
        .split(|ch: char| {
            ch == '.' || ch == '_' || ch == '-' || ch == '+' || ch == '@' || ch.is_whitespace()
        })
        .filter(|part| !part.is_empty())
        .map(capitalize)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn from_email(email: &str) -> String {
    let local = match text(email).split('@').next() {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    if local.is_empty() {
        return String::new();
    }
    humanize(&local)
}

pub fn display_name(user: Option<&User>) -> String {
    let Some(user) = user else {
        return String::new();
    };
    let joined = text(&format!(
        "{} {}",
        text(&user.first_name),
        text(&user.last_name)
    ));
    for candidate in [
        text(&user.display_name),
        joined,
        text(&user.name),
        humanize(&user.username),
        from_email(&user.email),
    ] {
        if !candidate.is_empty() {
            return candidate;
        }
    }
    String::new()
}

pub fn profile_model(user: Option<&User>) -> Profile {
    let resolved = display_name(user);
    let name = if resolved.is_empty() {
        "User".to_string()
    } else {
        resolved
    };
    Profile {
        initials: initials_of(&name),
        name,
        email: match user {
            Some(value) => text(&value.email),
            None => String::new(),
        },
        resolved: !display_name(user).is_empty(),
    }
}

pub fn escape_html(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub fn footer_html(user: Option<&User>) -> String {
    let who = profile_model(user);
    let label = escape_html(&who.name);
    format!(
        "<div class=\"start-menu-user\" role=\"group\" aria-label=\"{label}\" title=\"{label}\">\
<div class=\"start-menu-avatar\" id=\"startMenuAvatar\" aria-hidden=\"true\">{}</div>\
<div class=\"start-menu-user-name\" id=\"startMenuUserName\">{label}</div></div>",
        escape_html(&who.initials)
    )
}

#[derive(Clone, Debug, Default)]
pub struct FooterState {
    pub avatar: String,
    pub name: String,
    pub aria: String,
}

pub struct StartMenuModel {
    pub snapshot: Option<User>,
    pub gb_user_profile: Option<User>,
    pub footer_mounted: bool,
    pub rendered: FooterState,
}

impl StartMenuModel {
    pub fn new() -> Self {
        Self {
            snapshot: None,
            gb_user_profile: None,
            footer_mounted: false,
            rendered: FooterState::default(),
        }
    }

    pub fn current(&self) -> Profile {
        profile_model(self.snapshot.as_ref())
    }

    fn paint(&mut self) {
        if !self.footer_mounted {
            return;
        }
        let who = self.current();
        self.rendered = FooterState {
            avatar: who.initials,
            name: who.name.clone(),
            aria: who.name,
        };
    }

    pub fn set_user(&mut self, user: Option<User>) {
        self.snapshot = user;
        self.paint();
    }

    pub fn mount_footer(&mut self) {
        self.footer_mounted = true;
        let who = self.current();
        self.rendered = FooterState {
            avatar: who.initials,
            name: who.name.clone(),
            aria: who.name,
        };
    }

    pub fn footer_state(&self) -> FooterState {
        self.rendered.clone()
    }

    pub fn event_user_profile(&mut self, detail: Option<User>) {
        let user = match detail {
            Some(user) => Some(user),
            None => self.gb_user_profile.clone(),
        };
        self.set_user(user);
    }

    pub fn event_session_ready(&mut self) {
        if self.snapshot.is_some() {
            self.set_user(None);
        }
    }

    pub fn ensure(&mut self) {
        if self.snapshot.is_none() {
            if let Some(user) = self.gb_user_profile.clone() {
                self.set_user(Some(user));
            }
        }
    }

    pub fn start_menu_html(&self) -> String {
        footer_html(self.snapshot.as_ref())
    }
}
