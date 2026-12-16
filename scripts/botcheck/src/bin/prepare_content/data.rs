use super::markdown::{self, Markdown};
use super::{Result, LOCALE};
use serde::{Deserialize, Serialize};
use serde_json::ser::{Formatter, Serializer};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::io;

#[derive(Deserialize)]
pub(super) struct Localized {
    pub en: String,
}

#[derive(Deserialize)]
pub(super) struct Page {
    pub slug: String,
    pub titles: Localized,
}

#[derive(Deserialize)]
pub(super) struct Part {
    pub pages: Vec<Page>,
    pub titles: Localized,
}

#[derive(Deserialize)]
pub(super) struct Edition {
    pub parts: Vec<Part>,
    pub page_content: BTreeMap<String, Localized>,
}

impl Edition {
    pub(super) fn titles(&self) -> BTreeMap<&str, &str> {
        self.parts
            .iter()
            .flat_map(|part| &part.pages)
            .map(|page| (page.slug.as_str(), page.titles.en.as_str()))
            .collect()
    }
}

pub(super) struct Owner {
    pub book: String,
    pub title: String,
    pub href: String,
}

#[derive(Serialize)]
pub(super) struct NavFile {
    locale: &'static str,
    books: NavBooks,
}

#[derive(Serialize)]
struct NavBooks {
    lite: BookNav,
    standard: BookNav,
    ops: BookNav,
    dev: BookNav,
    #[serde(skip_serializing_if = "Option::is_none")]
    legacy: Option<BookNav>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BookNav {
    pub book: &'static str,
    locale: &'static str,
    title: String,
    pub page_count: usize,
    pub parts: Vec<PartNav>,
}

#[derive(Serialize)]
pub(super) struct PartNav {
    index: usize,
    title: String,
    pages: Vec<PageNav>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PageNav {
    title: String,
    page_slug: String,
    href: String,
    description: String,
    minutes: usize,
}

pub(super) struct Generated {
    pub nav: BookNav,
    pub pages: Vec<RenderedPage>,
    pub pointer_count: usize,
}

pub(super) struct RenderedPage {
    pub filename: String,
    pub markdown: String,
}

impl NavFile {
    pub(super) fn new(
        lite: BookNav,
        standard: BookNav,
        ops: BookNav,
        dev: BookNav,
        legacy: Option<BookNav>,
    ) -> Self {
        Self {
            locale: LOCALE,
            books: NavBooks {
                lite,
                standard,
                ops,
                dev,
                legacy,
            },
        }
    }
}

impl Generated {
    pub(super) fn new(book: &'static str, title: &str) -> Self {
        Self {
            nav: BookNav {
                book,
                locale: LOCALE,
                title: title.to_string(),
                page_count: 0,
                parts: Vec::new(),
            },
            pages: Vec::new(),
            pointer_count: 0,
        }
    }

    pub(super) fn start_part(&mut self, title: &str) {
        self.nav.parts.push(PartNav {
            index: self.nav.parts.len(),
            title: title.to_string(),
            pages: Vec::new(),
        });
    }

    pub(super) fn add_page(
        &mut self,
        slug: &str,
        title: &str,
        body: &str,
        owner: Option<&Owner>,
        markdown: &Markdown,
    ) -> Result<()> {
        let part = self
            .nav
            .parts
            .last_mut()
            .ok_or("page must belong to a part")?;
        let book = self.nav.book;
        let order = self.nav.page_count + 1;
        let filename = format!("{}.md", slug.replace('/', "__"));
        let href = if book == "legacy" {
            format!("/{slug}.html")
        } else {
            format!("/{book}/{LOCALE}/{slug}.html")
        };
        let description = markdown.description(body);
        // Python's round ties to even. Count whole words before rounding so
        // the result is independent of floating-point representation.
        let count = markdown::words(body).count();
        let rounded_up = count % 200 > 100 || count % 400 == 300;
        let minutes = (count / 200 + if rounded_up { 1 } else { 0 }).max(1);
        let mut contents = format!(
            "---\nbook: {}\ntitle: {}\npart: {}\npartIndex: {}\norder: {order}\npageSlug: {}\ndescription: {}\nminutes: {minutes}\nheadings: {}\n",
            json(&book)?,
            json(&title)?,
            json(&part.title)?,
            part.index,
            json(&slug)?,
            json(&description)?,
            json(&markdown.headings(body))?,
        );
        if let Some(owner) = owner {
            writeln!(
                contents,
                "movedTo: {}\nmovedToTitle: {}\nmovedToBook: {}",
                json(&owner.href)?,
                json(&owner.title)?,
                json(&owner.book)?
            )?;
        }
        contents.push_str("---\n\n");
        contents.push_str(body);
        contents.push('\n');
        self.pages.push(RenderedPage {
            filename,
            markdown: contents,
        });
        self.nav.page_count = order;
        part.pages.push(PageNav {
            title: title.to_string(),
            page_slug: slug.to_string(),
            href,
            description,
            minutes,
        });
        Ok(())
    }
}

struct InlineJson;

impl Formatter for InlineJson {
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if first {
            Ok(())
        } else {
            writer.write_all(b", ")
        }
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }
}

fn json(value: &impl Serialize) -> Result<String> {
    let mut buffer = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut buffer, InlineJson))?;
    Ok(String::from_utf8(buffer)?)
}
