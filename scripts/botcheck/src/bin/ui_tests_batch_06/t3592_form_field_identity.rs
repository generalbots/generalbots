use super::common::{check, suite_file};
use super::form_fields::{accessible_name, is_labelable, scan, MARK};
use super::mini_dom::Document;

#[test]
fn issue_3592_form_field_identity_labels_compact_repeated_and_refreshes() {
    let source = suite_file("js/form-field-identity.js");
    check(
        source.contains("window.GBFormFields") && source.contains("scan: scan"),
        "module exposes GBFormFields.scan",
    );

    let mut doc = Document::new();
    doc.set_body_html(
        "<form id=\"record\">\n\
          <div class=\"form-group\">\n\
            <label for=\"contact-name\">Full name</label>\n\
            <input id=\"contact-name\" name=\"name\" placeholder=\"e.g. Maria\">\n\
          </div>\n\
          <div class=\"form-group\">\n\
            <input id=\"contact-email\" name=\"email\" placeholder=\"Email address\">\n\
          </div>\n\
          <div class=\"form-group\">\n\
            <input id=\"phone-a\" name=\"phone\" placeholder=\"Phone\">\n\
          </div>\n\
          <div class=\"form-group\">\n\
            <input id=\"phone-b\" name=\"phone\" placeholder=\"Phone\">\n\
          </div>\n\
          <input id=\"search\" type=\"search\" placeholder=\"Search tickets\">\n\
          <input id=\"hidden-one\" type=\"hidden\" name=\"secret\" value=\"x\">\n\
          <input id=\"file-one\" type=\"file\" name=\"upload\">\n\
          <input id=\"submit-one\" type=\"submit\" value=\"Save\">\n\
          <input id=\"check-one\" type=\"checkbox\" name=\"agree\">\n\
          <div class=\"form-group\">\n\
            <input id=\"required-one\" required placeholder=\"Account number\">\n\
          </div>\n\
        </form>",
    );
    scan(&mut doc);

    let name_input = doc.find_by_id("contact-name").unwrap_or(0);
    let name_label = doc.query(doc.body, "label[for=\"contact-name\"]");
    check(
        name_label.map(|label| doc.text_of(label) == "Full name").unwrap_or(false),
        "existing label is kept for the named field",
    );
    check(accessible_name(&doc, name_input) == "Full name", "existing label is the accessible name");

    let email = doc.find_by_id("contact-email").unwrap_or(0);
    let email_label = doc.query(doc.body, "label[for=\"contact-email\"]");
    check(email_label.is_some(), "unlabeled field in a form-group gets a visible label");
    let Some(email_label) = email_label else { return };
    check(doc.text_of(email_label) == "Email address", "generated label uses the localized placeholder text");
    check(doc.class_contains(email_label, "gb-form-field-label"), "generated label carries the shipped class");
    check(
        doc.get_attr(email_label, "for").as_deref() == Some("contact-email"),
        "generated label is bound to its own control",
    );
    check(
        accessible_name(&doc, email) == "Email address",
        "generated label names the control after the placeholder disappears",
    );
    check(
        doc.get_attr(email, MARK).as_deref() == Some("labeled"),
        "generated identity is marked on the control",
    );

    let search = doc.find_by_id("search").unwrap_or(0);
    check(
        doc.get_attr(search, "aria-label").as_deref() == Some("Search tickets"),
        "compact control gets a persistent aria-label",
    );
    check(
        doc.get_attr(search, MARK).as_deref() == Some("compact"),
        "compact identity is marked distinctly",
    );
    check(
        doc.query(doc.body, "label[for=\"search\"]").is_none(),
        "compact control does not gain a layout-breaking label",
    );

    let phone_a = doc.query(doc.body, "label[for=\"phone-a\"]");
    let phone_b = doc.query(doc.body, "label[for=\"phone-b\"]");
    check(phone_a.is_some() && phone_b.is_some(), "both repeated fields get labels");
    let Some(phone_a) = phone_a else { return };
    let Some(phone_b) = phone_b else { return };
    check(doc.text_of(phone_a) == "Phone (1)", "first repeated field is numbered");
    check(doc.text_of(phone_b) == "Phone (2)", "second repeated field is numbered");
    check(
        doc.get_attr(phone_a, "for").as_deref() == Some("phone-a")
            && doc.get_attr(phone_b, "for").as_deref() == Some("phone-b"),
        "each repeated label points at its own input",
    );
    let phone_a_input = doc.find_by_id("phone-a").unwrap_or(0);
    let phone_b_input = doc.find_by_id("phone-b").unwrap_or(0);
    check(
        accessible_name(&doc, phone_a_input) != accessible_name(&doc, phone_b_input),
        "repeated fields do not share one accessible name",
    );

    for (id, label) in [
        ("hidden-one", "hidden input is skipped"),
        ("file-one", "file input is skipped"),
        ("submit-one", "submit input is skipped"),
        ("check-one", "checkbox is skipped"),
    ] {
        let idx = doc.find_by_id(id).unwrap_or(0);
        check(!doc.has_attr(idx, MARK), label);
    }

    let required_one = doc.find_by_id("required-one").unwrap_or(0);
    let required_label = doc.query(doc.body, "label[for=\"required-one\"]");
    check(
        required_label.map(|label| doc.text_of(label) == "Account number*").unwrap_or(false),
        "required state stays visible beside the label",
    );
    let marker = required_label.and_then(|label| doc.query(label, ".gb-form-field-required"));
    check(marker.is_some(), "required marker is a separate aria-hidden span");
    check(
        marker
            .map(|mark| doc.get_attr(mark, "aria-hidden").as_deref() == Some("true"))
            .unwrap_or(false),
        "required marker is not read as part of the name",
    );
    check(is_labelable(&doc, required_one), "required field remains labelable");

    doc.set_attr(email, "placeholder", "Endereco de e-mail");
    doc.set_attr(search, "placeholder", "Buscar tickets");
    scan(&mut doc);
    let translated_label = doc.query(doc.body, "label[for=\"contact-email\"]");
    check(
        translated_label.map(|label| doc.text_of(label) == "Endereco de e-mail").unwrap_or(false),
        "generated label follows a late translation",
    );
    check(
        doc.query_all(doc.body, "label[for=\"contact-email\"]").len() == 1,
        "a second scan does not duplicate the generated label",
    );
    check(
        doc.get_attr(search, "aria-label").as_deref() == Some("Buscar tickets"),
        "compact aria-label follows a late translation",
    );

    doc.set_value(email, "maria@example.com");
    doc.set_attr(email, "placeholder", "");
    doc.set_attr(search, "placeholder", "");
    scan(&mut doc);
    check(
        accessible_name(&doc, email) == "Endereco de e-mail",
        "visible label survives an empty placeholder",
    );
    check(
        doc.get_attr(search, "aria-label").as_deref() == Some("Buscar tickets"),
        "compact name survives an empty placeholder",
    );
    check(doc.value(email) == "maria@example.com", "scanning the field does not touch its value");

    doc.set_body_html(
        "<div class=\"form-group\"><label for=\"other\">Other field</label>\
         <input id=\"orphan\" placeholder=\"Orphan value\"></div>",
    );
    scan(&mut doc);
    let orphan = doc.find_by_id("orphan").unwrap_or(0);
    let orphan_label = doc.query(doc.body, "label[for=\"orphan\"]");
    check(
        accessible_name(&doc, orphan) == "Orphan value",
        "wrong-for label is not reused as the field name",
    );
    check(
        orphan_label.map(|label| doc.text_of(label) == "Orphan value").unwrap_or(false),
        "collision produces a correct generated label",
    );
}
