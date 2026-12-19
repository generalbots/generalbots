use super::support::{css_block, regex, require_match, require_text, suite};

fn px(value: &str) -> f64 {
    let re = regex(r"^(-?\d+(?:\.\d+)?)px$");
    let trimmed = value.trim();
    let capture = re
        .captures(trimmed)
        .unwrap_or_else(|| { assert!(false, "not a px value: {value}"); unreachable!() });
    capture
        .get(1)
        .and_then(|item| item.as_str().parse::<f64>().ok())
        .unwrap_or_else(|| { assert!(false, "not a number: {value}"); unreachable!() })
}

fn token(text: &str, name: &str) -> String {
    let pattern = format!(r"--{name}\s*:\s*([^;]+);");
    let re = regex(&pattern);
    re.captures(text)
        .and_then(|capture| capture.get(1))
        .map(|item| item.as_str().trim().to_string())
        .unwrap_or_else(|| { assert!(false, "missing token --{name}"); unreachable!() })
}

struct Geometry {
    dialog_height: f64,
    content: f64,
    max_scroll: f64,
    account_top: f64,
    to_top: f64,
    send_top_at_bottom: f64,
    send_bottom_at_bottom: f64,
}

const ROWS: [(&str, f64); 7] = [
    ("account", 33.0),
    ("to", 79.0),
    ("cc", 112.0),
    ("subject", 33.0),
    ("toolbar", 52.0),
    ("editor", 88.0),
    ("actions", 52.0),
];

fn geometry(height: f64, content: f64, space1: f64, space2: f64) -> Geometry {
    let dialog_height = height - 8.0;
    let max_scroll = (content - dialog_height).max(0.0);
    let account_top = space2;
    let to_top = account_top + 33.0 + space1;
    let send_bottom = content - space2;
    let send_top_at_rest = send_bottom - 52.0;
    let send_top_at_bottom = send_top_at_rest - max_scroll;
    Geometry {
        dialog_height,
        content,
        max_scroll,
        account_top,
        to_top,
        send_top_at_bottom,
        send_bottom_at_bottom: send_bottom - max_scroll,
    }
}

#[test]
fn short_viewport_css_keeps_one_scroll_owner_from_the_top() {
    let compose = suite("mail/mail/05_compose_status.css");
    let modal = suite("mail/mail/02_modal.css");
    let tokens = suite("css/identity-tokens.css");
    let manifest = suite("mail/mail.css");
    let page = suite("mail/mail.html");

    let short_media = "@media (max-width: 768px) and (max-height: 600px) {";
    let short = css_block(&compose, short_media, 1);
    let short_dialog = css_block(&short, "#compose-modal[open] {", 1);
    let short_slot = css_block(&short, "#compose-modal #mailTplSlot2 {", 1);
    let short_form = css_block(&short, "#compose-modal .compose-form {", 1);
    let short_body = css_block(&short, "#compose-modal .compose-form > .compose-body {", 1);

    let base_dialog = css_block(&modal, "dialog.modal[open] {", 1);
    require_match(
        &base_dialog,
        r"align-items:\s*center",
        "base native dialog centres oversized compose form",
    );
    assert!(
        !regex(r"align-items:\s*center").is_match(&short_dialog),
        "short dialog no longer centres the form"
    );
    require_match(&short_dialog, r"align-items:\s*stretch", "short dialog stretches from top");
    require_match(
        &short_dialog,
        r"height:\s*calc\(100dvh - 8px\)",
        "short dialog keeps remaining viewport height",
    );

    require_match(&short_slot, r"display:\s*block", "slot is a plain scroll container");
    require_match(&short_slot, r"height:\s*100%", "slot fills dialog height");
    require_match(&short_slot, r"max-height:\s*100%", "slot cannot outgrow dialog");
    require_match(&short_slot, r"min-height:\s*0", "slot can shrink below content");
    require_match(&short_slot, r"overflow-y:\s*auto", "slot owns vertical gesture");
    require_match(&short_slot, r"overflow-x:\s*hidden", "no horizontal page scroll");
    require_match(
        &short_slot,
        r"overscroll-behavior:\s*contain",
        "scroll gesture stays in dialog",
    );
    assert!(
        !regex(r"overflow-y:\s*auto").is_match(&short_dialog),
        "dialog itself is not a second vertical scroll owner"
    );

    require_match(&short_form, r"flex:\s*0 0 auto", "short form keeps natural height");
    require_match(
        &short_form,
        r"padding:\s*var\(--id-space-2\)",
        "short form keeps 8px padding",
    );
    require_match(
        &short_form,
        r"gap:\s*var\(--id-space-1\)",
        "short form keeps 4px row gap",
    );

    require_match(&short_body, r"flex:\s*0 0 auto", "short editor keeps natural height");
    require_match(
        &short_body,
        r"overflow-y:\s*visible",
        "short editor is not a competing scroll owner",
    );
    require_match(&short_body, r"min-height:\s*4rem", "short editor keeps 4rem writing area");

    let auto_scrollers = regex(r"overflow-y:\s*auto").find_iter(&short).count();
    assert_eq!(
        auto_scrollers, 1,
        "short viewport has exactly one vertical scroll owner"
    );

    let space1 = px(&token(&tokens, "id-space-1"));
    let space2 = px(&token(&tokens, "id-space-2"));
    assert_eq!(space1, 4.0, "short row gap is 4px identity space");
    assert_eq!(space2, 8.0, "short form padding is 8px identity space");

    let form_padding = space2 * 2.0;
    let gaps = (ROWS.len() as f64 - 1.0) * space1;
    let rows_total: f64 = ROWS.iter().map(|(_, height)| *height).sum();
    let content = form_padding + gaps + rows_total;
    assert_eq!(content, 489.0, "populated compose form is 489px at 360px");

    for height in [400.0, 480.0] {
        let g = geometry(height, content, space1, space2);
        assert!(g.account_top >= 0.0, "360x{height}: account starts at/below dialog top");
        assert!(g.to_top > g.account_top, "360x{height}: To follows account");
        assert!(
            g.content > g.dialog_height,
            "360x{height}: form taller than dialog and must scroll"
        );
        assert!(g.max_scroll > 0.0, "360x{height}: slot has a scroll range");
        assert!(
            g.send_top_at_bottom >= 0.0,
            "360x{height}: Send stays below top edge when scrolled"
        );
        assert!(
            g.send_bottom_at_bottom <= g.dialog_height,
            "360x{height}: Send fits inside dialog at max scroll"
        );
        assert!(
            g.account_top + 33.0 <= g.dialog_height,
            "360x{height}: account row inside initial dialog bounds"
        );
        assert!(
            g.to_top + 79.0 <= g.dialog_height,
            "360x{height}: To row inside initial dialog bounds"
        );
    }

    require_match(
        &manifest,
        r"mail/05_compose_status\.css\?v=4",
        "mail manifest busts compose-status cache",
    );
    require_text(&page, "mail.css?v=", "mail page loads versioned manifest");
    let version_re = regex(r"mail\.css\?v=(\d+)");
    let version = version_re
        .captures(&page)
        .and_then(|capture| capture.get(1))
        .and_then(|item| item.as_str().parse::<u32>().ok())
        .unwrap_or_else(|| { assert!(false, "mail.css version"); unreachable!() });
    assert!(
        version >= 9,
        "mail page loads a manifest at least as new as v=9 (current v={version})"
    );
}
