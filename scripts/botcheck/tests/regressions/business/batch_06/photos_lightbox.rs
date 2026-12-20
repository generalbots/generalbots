use super::photos_wallpapers::Wallpapers;

pub struct Lightbox {
    path: String,
    name: String,
    url: String,
    pub fit: String,
    position: String,
    pub blob_calls: usize,
    pub undo_hidden: bool,
    status_text: String,
}

impl Lightbox {
    pub fn new() -> Self {
        Self {
            path: String::new(),
            name: String::new(),
            url: String::new(),
            fit: "cover".into(),
            position: "center".into(),
            blob_calls: 0,
            undo_hidden: true,
            status_text: String::new(),
        }
    }

    pub fn open(&mut self, path: &str, name: &str) {
        self.path = path.to_string();
        self.name = name.to_string();
        self.fit = "cover".into();
        self.position = "center".into();
        self.blob_calls += 1;
        self.url = format!("blob:{path}");
    }

    pub fn click_fit(&mut self) {
        self.fit = "contain".into();
    }

    pub fn set_position(&mut self, value: &str) {
        self.position = if value.is_empty() { "center".into() } else { value.to_string() };
    }

    pub fn apply(&mut self, wallpapers: &mut Wallpapers) -> bool {
        if self.url.is_empty() {
            return false;
        }
        let ok = wallpapers.set_photo(
            &self.path, &self.name, &self.url, &self.fit, &self.position,
        );
        if !ok {
            self.status_text =
                "Could not save the background preference. The previous background is unchanged.".into();
            return false;
        }
        self.status_text = "Background applied. The source image was not changed.".into();
        self.undo_hidden = wallpapers.lb_undo_hidden;
        true
    }

    pub fn status(&self) -> &str {
        &self.status_text
    }
}
