//! Page embeds: every suite figure is wrapped in the scrollable figure block.

use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| error.to_string())
}

fn full_wrapper_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        compile(
            r#"<figure class="gb-screen"><div class="gb-screen-scroll"><img src="(?P<src>[^"]*assets/suite/(?P<name>[a-z0-9-]+\.svg))" alt="(?P<alt>[^"]*)" width="(?P<w>\d+)" height="(?P<h>\d+)"></div></figure>"#,
        )
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn any_wrapper_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        compile(
            r#"<figure class="gb-screen"><div class="gb-screen-scroll"><img\b[^>]*src="(?P<src>[^"]*assets/suite/[a-z0-9-]+\.svg)"[^>]*></div></figure>"#,
        )
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn bare_img_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| {
        compile(r#"<img\b[^>]*src="(?P<src>[^"]*assets/suite/[a-z0-9-]+\.svg)"[^>]*>"#)
    }) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn md_img_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"!\[(?P<alt>[^\]]*)\]\((?P<src>[^)]*assets/suite/[a-z0-9-]+\.svg)\)")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn alt_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r#"\balt="([^"]*)""#)) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

fn name_re() -> Result<&'static Regex, String> {
    static RE: OnceLock<Result<Regex, String>> = OnceLock::new();
    match RE.get_or_init(|| compile(r"assets/suite/([a-z0-9-]+\.svg)")) {
        Ok(re) => Ok(re),
        Err(error) => Err(error.clone()),
    }
}

pub fn escape_quotes(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn unescape_xml(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub fn wrapper(src: &str, alt: &str, width: i64, height: i64) -> String {
    format!(
        "<figure class=\"gb-screen\"><div class=\"gb-screen-scroll\"><img src=\"{src}\" alt=\"{}\" width=\"{width}\" height=\"{height}\"></div></figure>",
        escape_quotes(alt)
    )
}

pub fn dims(svg: &str) -> Result<(i64, i64), String> {
    let width_re = compile(r#"\bwidth="(\d+)""#)?;
    let height_re = compile(r#"\bheight="(\d+)""#)?;
    let width = match width_re.captures(svg) {
        Some(caps) => caps.get(1).map_or("", |m| m.as_str()).parse::<i64>().ok(),
        None => None,
    };
    let height = match height_re.captures(svg) {
        Some(caps) => caps.get(1).map_or("", |m| m.as_str()).parse::<i64>().ok(),
        None => None,
    };
    match (width, height) {
        (Some(width), Some(height)) => Ok((width, height)),
        _ => Err("embeds: generated SVG has no width/height".to_owned()),
    }
}

fn alt_text(tag: &str) -> Result<String, String> {
    let alt = alt_re()?;
    let captured = match alt.captures(tag) {
        Some(caps) => caps.get(1).map_or("", |m| m.as_str()).to_owned(),
        None => String::new(),
    };
    Ok(unescape_xml(&captured))
}

pub fn rewrite(text: &str, sizes: &BTreeMap<String, (i64, i64)>) -> Result<(String, usize), String> {
    let any = any_wrapper_re()?;
    let normalized = any.replace_all(text, |caps: &regex::Captures<'_>| {
        let whole = caps.get(0).map_or("", |m| m.as_str());
        let src = caps.name("src").map_or("", |m| m.as_str());
        let alt = match alt_text(whole) {
            Ok(value) => value,
            Err(_) => String::new(),
        };
        format!("<img src=\"{src}\" alt=\"{}\">", escape_quotes(&alt))
    });
    let mut count = 0usize;
    let names = name_re()?;
    let wrap = |src: &str, alt: &str| -> Option<String> {
        let captured = names.captures(src)?;
        let name = captured.get(1).map_or("", |m| m.as_str());
        let (width, height) = *sizes.get(name)?;
        Some(wrapper(src, alt, width, height))
    };
    let bare = bare_img_re()?;
    let mut current = normalized.into_owned();
    {
        let mut next = String::new();
        let mut last = 0usize;
        for caps in bare.captures_iter(&current) {
            let (start, end, tag) = match caps.get(0) {
                Some(m) => (m.start(), m.end(), m.as_str()),
                None => continue,
            };
            let src = caps.name("src").map_or("", |m| m.as_str());
            let alt = match alt_text(tag) {
                Ok(value) => value,
                Err(_) => String::new(),
            };
            next.push_str(&current[last..start]);
            match wrap(src, &alt) {
                Some(built) => {
                    count += 1;
                    next.push_str(&built);
                }
                None => next.push_str(tag),
            }
            last = end;
        }
        next.push_str(&current[last..]);
        current = next;
    }
    let markdown = md_img_re()?;
    let mut next = String::new();
    let mut last = 0usize;
    for caps in markdown.captures_iter(&current) {
        let (start, end, tag) = match caps.get(0) {
            Some(m) => (m.start(), m.end(), m.as_str()),
            None => continue,
        };
        let src = caps.name("src").map_or("", |m| m.as_str());
        let alt = caps.name("alt").map_or("", |m| m.as_str());
        next.push_str(&current[last..start]);
        match wrap(src, alt) {
            Some(built) => {
                count += 1;
                next.push_str(&built);
            }
            None => next.push_str(tag),
        }
        last = end;
    }
    next.push_str(&current[last..]);
    current = next;
    Ok((current, count))
}

pub fn problems(text: &str, sizes: &BTreeMap<String, (i64, i64)>) -> Result<Vec<String>, String> {
    let full = full_wrapper_re()?;
    let any = any_wrapper_re()?;
    let bare = bare_img_re()?;
    let markdown = md_img_re()?;
    let mut issues: Vec<String> = Vec::new();
    let mut canonical: BTreeMap<(usize, usize), (String, i64, i64)> = BTreeMap::new();
    for caps in full.captures_iter(text) {
        let whole = match caps.get(0) {
            Some(m) => m,
            None => continue,
        };
        let name = caps.name("name").map_or("", |m| m.as_str()).to_owned();
        let w = caps
            .name("w")
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .unwrap_or(0);
        let h = caps
            .name("h")
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .unwrap_or(0);
        canonical.insert((whole.start(), whole.end()), (name, w, h));
    }
    let mut wrapped: Vec<(usize, usize)> = Vec::new();
    for matched in any.find_iter(text) {
        let line = text[..matched.start()].matches('\n').count() + 1;
        wrapped.push((matched.start(), matched.end()));
        let exact = match canonical.get(&(matched.start(), matched.end())) {
            Some(found) => found,
            None => {
                issues.push(format!(
                    "EMBED line {line}: gb-screen wrapper is not the generated form"
                ));
                continue;
            }
        };
        let name = &exact.0;
        let expected = match sizes.get(name) {
            Some(expected) => expected,
            None => continue,
        };
        let declared = (exact.1, exact.2);
        if declared != *expected {
            issues.push(format!(
                "EMBED line {line}: {name} declares {}x{}, asset is {}x{}",
                declared.0, declared.1, expected.0, expected.1
            ));
        }
    }
    let mut masked: Vec<char> = text.chars().collect();
    for (start, end) in wrapped {
        let start_char = text[..start].chars().count();
        let end_char = text[..end].chars().count();
        for slot in masked.iter_mut().take(end_char).skip(start_char) {
            *slot = ' ';
        }
    }
    let remaining: String = masked.into_iter().collect();
    for caps in bare.captures_iter(&remaining) {
        let matched = match caps.get(0) {
            Some(matched) => matched,
            None => continue,
        };
        let line = remaining[..matched.start()].matches('\n').count() + 1;
        let src = caps.name("src").map_or("", |m| m.as_str());
        let name = src.rsplit('/').next().unwrap_or(src);
        issues.push(format!("EMBED line {line}: bare <img> for {name}"));
    }
    for caps in markdown.captures_iter(&remaining) {
        let matched = match caps.get(0) {
            Some(matched) => matched,
            None => continue,
        };
        let line = remaining[..matched.start()].matches('\n').count() + 1;
        let src = caps.name("src").map_or("", |m| m.as_str());
        let name = src.rsplit('/').next().unwrap_or(src);
        issues.push(format!("EMBED line {line}: markdown image for {name}"));
    }
    Ok(issues)
}
