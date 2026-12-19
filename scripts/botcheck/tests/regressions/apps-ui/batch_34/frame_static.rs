use crate::apps_ui::batch_34::folder_root::frame::{contract, is_compact_width, AdoptOptions, FrameEnv};
use crate::apps_ui::batch_34::folder_root::support::{read_rel, regex, require};
use std::path::Path;

pub struct FrameAppSpec {
    pub id: &'static str,
    pub rail: &'static str,
    pub header: &'static str,
    pub content: Option<&'static str>,
    pub commands: Option<&'static str>,
    pub item_selector: &'static str,
    pub persist: &'static str,
    pub header_fallback: bool,
}

pub const APP_SPECS: [FrameAppSpec; 4] = [
    FrameAppSpec { id: "xrm", rail: ".xrm-tabs", header: ".xrm-header", content: None, commands: None, item_selector: ".xrm-tab", persist: "xrm", header_fallback: false },
    FrameAppSpec { id: "people", rail: ".tab-nav", header: ".people-header", content: Some(".people-content"), commands: None, item_selector: ".tab-btn", persist: "people", header_fallback: false },
    FrameAppSpec { id: "hr", rail: ".tab-bar", header: ".app-header", content: Some(".hr-frame-content"), commands: None, item_selector: ".tab", persist: "hr", header_fallback: false },
    FrameAppSpec { id: "settings", rail: ".settings-sidebar", header: ".settings-frame-header", content: Some(".settings-main"), commands: Some(".settings-find"), item_selector: ".settings-nav .nav-item", persist: "settings", header_fallback: true },
];

pub fn auto_init(env: &mut FrameEnv) -> Result<usize, String> {
    let mut roots = env.dom.doc_query_all("[data-gb-frame]");
    for root in env.dom.doc_query_all("[data-gb-app='settings'].gb-app") {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let mut count = 0;
    for root in roots {
        let id = env
            .dom
            .attr(root, "data-gb-frame")
            .filter(|value| !value.is_empty())
            .or_else(|| env.dom.attr(root, "data-gb-app"))
            .unwrap_or("")
            .to_string();
        if let Some(spec) = APP_SPECS.iter().find(|spec| spec.id == id) {
            let rail = env.dom.query(root, spec.rail);
            let items = rail.map(|rail| env.dom.query_all(rail, spec.item_selector));
            let mut opts = AdoptOptions::new(spec.rail);
            opts.header = Some(spec.header.to_string());
            opts.header_fallback = spec.header_fallback;
            opts.content = spec.content.map(|v| v.to_string());
            opts.commands = spec.commands.map(|v| v.to_string());
            opts.persist = Some(spec.persist.to_string());
            opts.items = items;
            if env.adopt(root, &opts)?.is_some() {
                count += 1;
            }
        }
    }
    Ok(count)
}

struct DemoRoot {
    root: usize,
    header: usize,
    rail: usize,
    content: usize,
}

fn demo_button(env: &mut FrameEnv, view: &str) -> usize {
    let el = env.dom.create("button");
    env.dom.set_attr(el, "data-gb-view", view);
    env.dom.set_text(el, view);
    el
}

fn demo_root(env: &mut FrameEnv, width: f64) -> DemoRoot {
    let root = env.dom.create("div");
    env.dom.set_attr(root, "data-gb-frame", "demo");
    env.dom.nodes[root].rect.width = width;
    let header = env.dom.create("header");
    env.dom.set_class_name(header, "demo-header");
    let rail = env.dom.create("nav");
    env.dom.set_class_name(rail, "demo-rail");
    for view in ["one", "two", "three"] {
        let button = demo_button(env, view);
        env.dom.append(rail, button);
    }
    let content = env.dom.create("div");
    env.dom.set_class_name(content, "demo-content");
    env.dom.append(root, header);
    env.dom.append(root, rail);
    env.dom.append(root, content);
    let body = env.dom.body;
    env.dom.append(body, root);
    DemoRoot { root, header, rail, content }
}

fn demo_opts(items: Vec<usize>, activate: bool) -> AdoptOptions {
    AdoptOptions {
        rail: ".demo-rail".into(),
        header: Some(".demo-header".into()),
        content: Some(".demo-content".into()),
        persist: Some("demo".into()),
        items: Some(items),
        activate,
        ..AdoptOptions::default()
    }
}

pub fn run_fixture_checks() -> Result<(), String> {
    // adopt labels existing slots and creates one toggle and select.
    let mut env = FrameEnv::new();
    let dom = demo_root(&mut env, 1200.0);
    let items = env.dom.nodes[dom.rail].children.clone();
    let state = env.adopt(dom.root, &demo_opts(items, true))?.ok_or_else(|| "adopt returned null".to_string())?;
    require(env.dom.has_class(dom.root, "gb-frame"), "root becomes frame")?;
    require(env.dom.has_class(dom.rail, "gb-frame-rail"), "existing rail keeps markup")?;
    require(env.dom.has_class(dom.header, "gb-frame-header"), "header is commands slot")?;
    require(env.dom.has_class(dom.content, "gb-frame-content"), "content keeps node")?;
    let toggle = env.dom.query(dom.root, ".gb-frame-toggle").ok_or_else(|| "toggle missing".to_string())?;
    require(env.toggle_id(state) == toggle, "one collapse control in header")?;
    require(env.dom.attr(toggle, "aria-expanded") == Some("true"), "expanded announced")?;
    let rail_id = env.dom.nodes[dom.rail].id.clone();
    require(env.dom.attr(toggle, "aria-controls") == Some(rail_id.as_str()), "toggle names rail")?;
    let select = env.select_id(state);
    require(env.dom.has_class(select, "gb-frame-nav-select"), "one compact select created")?;
    require(env.dom.nodes[select].children.len() == 3, "select carries every destination")?;
    let option1 = env.dom.nodes[select].children[1];
    require(env.dom.nodes[option1].value == "two", "option value is view id")?;
    require(env.dom.nodes[select].hidden, "select hidden while rail expanded")?;
    for &item in &env.dom.nodes[dom.rail].children.clone() {
        require(env.dom.has_class(item, "gb-frame-nav-item"), "destination joins model")?;
        require(env.dom.attr(item, "title").map(|v| !v.is_empty()).unwrap_or(false), "destination keeps title")?;
        let first = env.dom.text_content(item).chars().next().unwrap_or(' ').to_uppercase().to_string();
        require(env.dom.attr(item, "data-gb-glyph") == Some(first.as_str()), "text item keeps initial")?;
    }
    env.select_change(state, "two");
    require(env.activation_log == vec!["two"], "select runs activate once")?;
    let first_item = env.dom.nodes[dom.rail].children[0];
    env.dom.add_class(first_item, "active");
    env.measure(state);
    require(env.dom.nodes[select].value == "one", "rail active feeds same select")?;

    // width switches presentation.
    let mut env = FrameEnv::new();
    let dom = demo_root(&mut env, 1200.0);
    let items = env.dom.nodes[dom.rail].children.clone();
    let state = env.adopt(dom.root, &demo_opts(items, false))?.ok_or_else(|| "adopt width".to_string())?;
    require(is_compact_width(900.0), "900px compact")?;
    require(!is_compact_width(901.0), "901px keeps rail")?;
    env.set_compact(state, true);
    require(env.dom.has_class(dom.root, "is-compact"), "compact mode on frame")?;
    require(env.dom.nodes[dom.rail].hidden, "rail leaves layout")?;
    let select = env.select_id(state);
    let toggle = env.toggle_id(state);
    require(!env.dom.nodes[select].hidden && env.dom.nodes[select].tab_index == 0, "select carries navigation")?;
    require(env.dom.nodes[toggle].hidden, "toggle leaves compact mode")?;
    env.set_compact(state, false);
    require(!env.dom.nodes[dom.rail].hidden && env.dom.nodes[select].hidden, "expanding restores rail and hides select")?;

    // collapse announces, Escape closes/restores focus, state persists.
    let mut env = FrameEnv::new();
    let dom = demo_root(&mut env, 1200.0);
    let items = env.dom.nodes[dom.rail].children.clone();
    let state = env.adopt(dom.root, &demo_opts(items, false))?.ok_or_else(|| "adopt collapse".to_string())?;
    require(!env.collapsed(state), "starts expanded")?;
    env.set_collapsed(state, true);
    require(env.dom.has_class(dom.rail, "is-collapsed"), "rail collapses")?;
    let toggle = env.toggle_id(state);
    require(env.dom.attr(toggle, "aria-expanded") == Some("false"), "collapse announced")?;
    require(env.storage_get("gb-frame:demo:rail-collapsed") == Some("1"), "choice persisted")?;
    env.set_collapsed(state, false);
    let child = env.dom.nodes[dom.rail].children[0];
    env.dom.focus(child);
    env.keydown_escape(state, child);
    require(env.collapsed(state), "Escape collapses rail")?;
    require(env.dom.active_element == Some(toggle), "focus returns to toggle")?;
    let again = demo_root(&mut env, 1200.0);
    let items = env.dom.nodes[again.rail].children.clone();
    let restored = env.adopt(again.root, &demo_opts(items, false))?.ok_or_else(|| "adopt restore".to_string())?;
    require(env.collapsed(restored), "reopening restores collapsed rail")?;

    // adopt idempotent and survives swapped rail.
    let mut env = FrameEnv::new();
    let dom = demo_root(&mut env, 1200.0);
    let items = env.dom.nodes[dom.rail].children.clone();
    let first = env.adopt(dom.root, &demo_opts(items.clone(), false))?.ok_or_else(|| "adopt first".to_string())?;
    require(env.dom.children_with_class(dom.header, "gb-frame-toggle").len() == 1, "one toggle first adopt")?;
    require(env.dom.children_with_class(dom.header, "gb-frame-nav-select").len() == 1, "one select first adopt")?;
    let again = env.adopt(dom.root, &demo_opts(items.clone(), false))?.ok_or_else(|| "adopt second".to_string())?;
    require(again == first, "second adopt returns same state")?;
    require(env.dom.children_with_class(dom.header, "gb-frame-toggle").len() == 1, "no duplicate toggle")?;
    require(env.dom.children_with_class(dom.header, "gb-frame-nav-select").len() == 1, "no duplicate select")?;
    env.dom.detach(dom.rail);
    let rail = env.dom.create("nav");
    env.dom.set_class_name(rail, "demo-rail");
    for view in ["alpha", "beta"] {
        let button = demo_button(&mut env, view);
        env.dom.append(rail, button);
    }
    env.dom.append(dom.root, rail);
    let swapped_items = env.dom.nodes[rail].children.clone();
    let swapped = env.adopt(dom.root, &demo_opts(swapped_items, false))?.ok_or_else(|| "adopt swapped".to_string())?;
    require(swapped != first && env.rail_id(swapped) == rail, "swapped rail bound")?;
    require(env.dom.children_with_class(dom.header, "gb-frame-toggle").len() == 1, "still one toggle")?;
    require(env.dom.nodes[env.select_id(swapped)].children.len() == 2, "select follows new destinations")?;

    // Settings creates real header before content and survives rail swap.
    let mut env = FrameEnv::new();
    let root = env.dom.create("div");
    env.dom.set_class_name(root, "settings-layout");
    env.dom.set_attr(root, "data-gb-app", "settings");
    let rail = env.dom.create("aside");
    env.dom.set_class_name(rail, "settings-sidebar");
    let find = env.dom.create("div");
    env.dom.set_class_name(find, "settings-find");
    env.dom.append(rail, find);
    let content = env.dom.create("main");
    env.dom.set_class_name(content, "settings-main");
    env.dom.append(root, rail);
    env.dom.append(root, content);
    let body = env.dom.body;
    env.dom.append(body, root);
    let profile = env.dom.create("a");
    env.dom.set_attr(profile, "href", "#profile");
    env.dom.set_text(profile, "Profile");
    let security = env.dom.create("a");
    env.dom.set_attr(security, "href", "#security");
    env.dom.set_text(security, "Security");
    env.dom.append(rail, profile);
    env.dom.append(rail, security);
    let settings_opts = |items: Vec<usize>| AdoptOptions {
        rail: ".settings-sidebar".into(),
        header: Some(".settings-frame-header".into()),
        header_fallback: true,
        content: Some(".settings-main".into()),
        commands: Some(".settings-find".into()),
        items: Some(items),
        persist: Some("settings".into()),
        activate: false,
    };
    let state = env.adopt(root, &settings_opts(vec![profile, security]))?.ok_or_else(|| "settings adopt".to_string())?;
    let header = env.header_id(state).ok_or_else(|| "settings header missing".to_string())?;
    let root_children = env.root_children(root);
    let header_pos = root_children.iter().position(|&id| id == header).unwrap_or(999);
    let content_pos = root_children.iter().position(|&id| id == content).unwrap_or(0);
    require(header_pos < content_pos, "header sits before content")?;
    require(env.dom.contains(header, find), "find command belongs to header")?;
    let select = env.select_id(state);
    require(env.dom.nodes[select].children.len() == 2, "both settings destinations reach select")?;
    let first_option = env.dom.nodes[select].children[0];
    require(env.dom.nodes[first_option].value == "profile", "anchor hash is view id")?;
    env.dom.detach(rail);
    let rail2 = env.dom.create("aside");
    env.dom.set_class_name(rail2, "settings-sidebar");
    let appearance = env.dom.create("a");
    env.dom.set_attr(appearance, "href", "#appearance");
    env.dom.set_text(appearance, "Appearance");
    env.dom.append(rail2, appearance);
    env.dom.append(root, rail2);
    let again = env.adopt(root, &settings_opts(vec![appearance]))?.ok_or_else(|| "settings adopt swap".to_string())?;
    require(env.header_id(again) == Some(header), "generated header survives rail swap")?;
    require(env.dom.contains(header, find), "find command stays mounted")?;
    require(env.dom.children_with_class(root, "gb-frame-header").len() == 1, "no duplicate header")?;
    require(env.dom.nodes[env.select_id(again)].children.len() == 1, "select follows swapped destinations")?;

    // Registry exposes four opt-ins and auto-init is safe on swaps.
    let mut ids: Vec<&str> = APP_SPECS.iter().map(|spec| spec.id).collect();
    ids.sort();
    require(ids == vec!["hr", "people", "settings", "xrm"], "four app specs")?;
    for spec in &APP_SPECS {
        require(!spec.rail.is_empty() && !spec.persist.is_empty(), format!("{} declares rail and persist", spec.id))?;
    }
    let mut env = FrameEnv::new();
    let root = env.dom.create("div");
    env.dom.set_attr(root, "data-gb-frame", "hr");
    env.dom.nodes[root].rect.width = 1200.0;
    let header = env.dom.create("header");
    env.dom.set_class_name(header, "app-header");
    let rail = env.dom.create("nav");
    env.dom.set_class_name(rail, "tab-bar");
    for view in ["employees", "payroll"] {
        let tab = env.dom.create("button");
        env.dom.set_class_name(tab, "tab");
        env.dom.set_attr(tab, "data-tab", view);
        env.dom.set_text(tab, view);
        env.dom.append(rail, tab);
    }
    let content = env.dom.create("div");
    env.dom.set_class_name(content, "hr-frame-content");
    env.dom.append(root, header);
    env.dom.append(root, rail);
    env.dom.append(root, content);
    let body = env.dom.body;
    env.dom.append(body, root);
    auto_init(&mut env)?;
    require(env.dom.has_class(root, "gb-frame"), "auto-init adopts opted-in root")?;
    auto_init(&mut env)?;
    require(env.dom.has_class(root, "gb-frame"), "re-running swap hook is safe")?;
    Ok(())
}

pub fn run_3658_static(root: &Path) -> Result<(), String> {
    let css = read_rel(root, "botui/ui/suite/css/gb-frame.css")?;
    let px = |name: &str| -> Result<i32, String> {
        let pattern = format!(r"--{name}:\s*(\d+)px");
        let re = regex(&pattern)?;
        let caps = re.captures(&css).ok_or_else(|| format!("--{name} is declared in gb-frame.css"))?;
        let value = caps.get(1).map(|m| m.as_str()).unwrap_or("0");
        value.parse::<i32>().map_err(|error| format!("--{name} px: {error}"))
    };
    let contract = contract();
    require(px("gb-frame-inset")? == contract.inset, "frame inset matches adapter")?;
    require(px("gb-frame-rail-width")? == contract.rail_width, "expanded rail matches 264px")?;
    require(px("gb-frame-rail-collapsed")? == contract.rail_collapsed, "collapsed rail matches 48px")?;
    require(px("gb-frame-compact-at")? == contract.compact_at, "compact breakpoint matches 900px")?;
    require(contract.inset == 6 && contract.gap == 6, "6px Assistant inset and gap")?;
    require(regex(r"gap:\s*var\(--gb-frame-gap\)")?.is_match(&css), "frame gap token drives grid gap")?;
    require(regex(r"border:\s*1px solid var\(--id-line\)")?.is_match(&css), "1px identity border on surfaces")?;
    require(regex(r"border-radius:\s*var\(--id-radius-panel\)")?.is_match(&css), "panel radius on surfaces")?;

    let inline_comment = regex(r"/\*.*?\*/")?;
    let hex = regex(r"#[0-9a-fA-F]{3,8}\b")?;
    let func = regex(r"\b(rgb|rgba|hsl|hsla)\(")?;
    let mut offenders = Vec::new();
    for line in css.split('\n') {
        if regex(r"^\s*(/\*|\*)")?.is_match(line) {
            continue;
        }
        let declaration = inline_comment.replace_all(line, "").to_string();
        if hex.is_match(&declaration) || func.is_match(&declaration) {
            offenders.push(line.trim().to_string());
        }
    }
    require(offenders.is_empty(), format!("hardcoded colours survive: {}", offenders.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")))?;
    let font_re = regex(r"^\s*font(-family)?:")?;
    let mut fonts = Vec::new();
    for line in css.split('\n') {
        if font_re.is_match(line) && !line.contains("var(--id-") {
            fonts.push(line.trim().to_string());
        }
    }
    require(fonts.is_empty(), format!("font declaration without identity token: {}", fonts.join(" | ")))?;

    let assets = ["/suite/css/gb-frame.css", "/suite/js/gb-frame.js", "/suite/js/gb-frame-apps.js"];
    for (file, id) in [("botui/ui/suite/xrm/xrm.html", "xrm"), ("botui/ui/suite/people/people.html", "people"), ("botui/ui/suite/hr/hr.html", "hr")] {
        let html = read_rel(root, file)?;
        require(html.contains(&format!("data-gb-frame=\"{id}\"")), format!("{file} opts in as {id}"))?;
        for asset in assets {
            require(html.contains(asset), format!("{file} loads {asset}"))?;
        }
    }
    let sidebar = read_rel(root, "botui/ui/suite/settings/partials/00_sidebar.html")?;
    for asset in assets {
        require(sidebar.contains(asset), format!("Settings rail partial loads {asset}"))?;
    }
    let settings_index = read_rel(root, "botui/ui/suite/settings/index.html")?;
    require(settings_index.contains("settings-layout"), "Settings root keeps settings-layout")?;
    require(settings_index.contains("data-gb-app=\"settings\""), "Settings root identifies app")?;
    let apps = read_rel(root, "botui/ui/suite/js/gb-frame-apps.js")?;
    for id in ["xrm", "people", "hr", "settings"] {
        require(regex(&format!(r"{id}:\s*\{{"))?.is_match(&apps), format!("gb-frame-apps.js declares {id} spec"))?;
    }
    require(regex(r#"people:\s*\{[\s\S]*?rail:\s*"\.tab-nav""#)?.is_match(&apps), "People binds tab-nav rail")?;
    require(regex(r#"hr:\s*\{[\s\S]*?rail:\s*"\.tab-bar""#)?.is_match(&apps), "HR binds tab-bar rail")?;
    require(regex(r#"settings:\s*\{[\s\S]*?commands:\s*"\.settings-find""#)?.is_match(&apps), "Settings moves find into header")?;

    let xrm_css = read_rel(root, "botui/ui/suite/xrm/xrm-workspace.css")?;
    require(!xrm_css.contains("width: 198px") && !regex(r"width:\s*198px")?.is_match(&xrm_css), "XRM rail no longer pins 198px")?;
    require(regex(r"\.xrm-container\.gb-frame > \.xrm-tabs")?.is_match(&xrm_css), "XRM rail is frame slot")?;
    require(
        regex(r"\.people-container\.gb-frame > \.tab-nav[\s\S]*?flex-direction:\s*column")?
            .is_match(&read_rel(root, "botui/ui/suite/people/people-layout-search.css")?),
        "People strip becomes vertical rail",
    )?;
    require(
        regex(r"\.hr-app\.gb-frame > \.tab-bar[\s\S]*?flex-direction:\s*column")?
            .is_match(&read_rel(root, "botui/ui/suite/hr/hr-frame.css")?),
        "HR tab bar becomes vertical rail",
    )?;
    require(regex(r"\.settings-layout\.gb-frame \.mobile-menu-toggle")?.is_match(&css), "Settings drawer toggle inside frame")?;
    require(read_rel(root, "botui/ui/suite/settings/settings-nav.js")?.contains("frameActive()"), "settings-nav never opens second nav")?;

    for locale in crate::apps_ui::batch_34::folder_root::support::LOCALES {
        let file = format!("botlib/locales/{locale}/desktop.ftl");
        let text = read_rel(root, &file)?;
        require(regex(r"(?m)^gb-frame-nav-label = .+$")?.is_match(&text), format!("{locale} carries gb-frame-nav-label"))?;
        require(regex(r"(?m)^sidebar-toggle = .+$")?.is_match(&text), format!("{locale} keeps sidebar-toggle"))?;
    }
    Ok(())
}
