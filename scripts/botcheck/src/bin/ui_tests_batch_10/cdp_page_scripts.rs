//! JavaScript DOM helper expressions used by cdp_page.js.

pub const SET_CONTENT_FN: &str = "(markup) => { document.open(); document.write(markup); document.close(); return document.readyState; }";
pub const STYLE_FN: &str = "(rules) => { const style = document.createElement(\"style\"); style.textContent = rules; document.head.appendChild(style); return true; }";
pub const CLICK_FN: &str = "(target) => { const element = document.querySelector(target); if (!element) throw new Error(\"no element matches \" + target); element.scrollIntoView({ block: \"center\" }); element.click(); return true; }";
pub const FILL_FN: &str = "(args) => { const element = document.querySelector(args.selector); if (!element) throw new Error(\"no element matches \" + args.selector); const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, \"value\").set; setter.call(element, args.value); element.dispatchEvent(new Event(\"input\", { bubbles: true })); element.dispatchEvent(new Event(\"change\", { bubbles: true })); return true; }";
pub const INPUT_VALUE_FN: &str = "(target) => { const element = document.querySelector(target); return element ? element.value : null; }";
pub const VISIBLE_PREDICATE_FN: &str = r#"function (args) {
  let element;
  try {
    element = document.querySelector(args.selector);
  } catch (error) {
    return false;
  }
  if (args.state === "detached") return !element;
  if (!element) return false;
  if (args.state === "attached") return true;
  const rect = element.getBoundingClientRect();
  const style = getComputedStyle(element);
  const visible = rect.width > 0 && rect.height > 0 && style.visibility !== "hidden" && style.display !== "none";
  return args.state === "hidden" ? !visible : visible;
}"#;

#[derive(Debug, Clone)]
pub struct VisibleElement {
    pub width: f64,
    pub height: f64,
    pub visibility: String,
    pub display: String,
}

pub fn visible_state(state: &str, element: Option<&VisibleElement>) -> bool {
    if state == "detached" {
        return element.is_none();
    }
    let Some(element) = element else { return false; };
    if state == "attached" {
        return true;
    }
    let visible = element.width > 0.0
        && element.height > 0.0
        && element.visibility != "hidden"
        && element.display != "none";
    if state == "hidden" {
        !visible
    } else {
        visible
    }
}
