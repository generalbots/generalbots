pub struct MobileState {
    pub mobile: bool,
    pub default_view: Option<String>,
    pub view_select: String,
    pub sidebar_open: bool,
    pub sidebar_aria_hidden: bool,
    pub sidebar_inert: bool,
    pub sidebar_backdrop_hidden: bool,
    pub sidebar_toggle_expanded: bool,
    pub panel_collapsed: bool,
    pub details_backdrop_hidden: bool,
    pub details_toggle_expanded: bool,
    pub details_close_expanded: bool,
    pub details_close_label: String,
    pub more_hidden: bool,
    pub more_toggle_expanded: bool,
    pub imported: bool,
    pub exported: Option<String>,
}

impl MobileState {
    pub fn boot(mobile: bool) -> Self {
        let mut state = Self {
            mobile,
            default_view: None,
            view_select: String::new(),
            sidebar_open: false,
            sidebar_aria_hidden: false,
            sidebar_inert: false,
            sidebar_backdrop_hidden: true,
            sidebar_toggle_expanded: false,
            panel_collapsed: true,
            details_backdrop_hidden: true,
            details_toggle_expanded: false,
            details_close_expanded: false,
            details_close_label: "Details".to_string(),
            more_hidden: true,
            more_toggle_expanded: false,
            imported: false,
            exported: None,
        };
        if mobile {
            state.default_view = Some("list".to_string());
            state.view_select = "list".to_string();
        }
        state.sync_drawer_accessibility();
        state
    }

    fn sync_drawer_accessibility(&mut self) {
        let closed_on_phone = self.mobile && !self.sidebar_open;
        if closed_on_phone {
            self.sidebar_aria_hidden = true;
            self.sidebar_inert = true;
        } else {
            self.sidebar_aria_hidden = false;
            self.sidebar_inert = false;
        }
    }

    pub fn open_sidebar(&mut self) {
        self.sidebar_open = true;
        self.sidebar_backdrop_hidden = false;
        self.sidebar_toggle_expanded = true;
        self.sync_drawer_accessibility();
    }

    pub fn close_sidebar(&mut self) {
        self.sidebar_open = false;
        self.sidebar_backdrop_hidden = true;
        self.sidebar_toggle_expanded = false;
        self.sync_drawer_accessibility();
    }

    pub fn toggle_sidebar(&mut self) {
        if self.sidebar_open {
            self.close_sidebar();
        } else {
            self.open_sidebar();
        }
    }

    pub fn sync_details(&mut self) {
        let open = !self.panel_collapsed;
        self.details_toggle_expanded = open;
        self.details_close_expanded = open;
        self.details_backdrop_hidden = !open;
        self.details_close_label = if open { "Close" } else { "Details" }.to_string();
    }

    pub fn open_details(&mut self) {
        self.panel_collapsed = false;
        self.sync_details();
    }

    pub fn close_details(&mut self) {
        self.panel_collapsed = true;
        self.sync_details();
    }

    pub fn toggle_details(&mut self) {
        if self.panel_collapsed {
            self.open_details();
        } else {
            self.close_details();
        }
    }

    pub fn set_panel_open_externally(&mut self) {
        self.panel_collapsed = false;
    }

    fn more_open(&self) -> bool {
        !self.more_hidden
    }

    pub fn toggle_more(&mut self) {
        if self.more_open() {
            self.more_hidden = true;
            self.more_toggle_expanded = false;
        } else {
            self.more_hidden = false;
            self.more_toggle_expanded = true;
        }
    }

    pub fn click_import(&mut self) {
        self.more_hidden = true;
        self.more_toggle_expanded = false;
        self.imported = true;
    }

    pub fn click_export(&mut self) {
        self.more_hidden = true;
        self.more_toggle_expanded = false;
        self.exported = Some("xml".to_string());
    }

    pub fn escape(&mut self) {
        if self.more_open() {
            self.more_hidden = true;
            self.more_toggle_expanded = false;
            return;
        }
        if !self.panel_collapsed {
            self.close_details();
            return;
        }
        if self.sidebar_open {
            self.close_sidebar();
        }
    }

    pub fn close_all(&mut self) {
        self.more_hidden = true;
        self.more_toggle_expanded = false;
        self.close_details();
        self.close_sidebar();
    }
}
