//! BASIC reference for code generation: the closed keyword catalog *with
//! signatures*.
//!
//! Names alone were not enough. Asked to write BASIC from a keyword list, the
//! model produced `SEND MAIL TO x SUBJECT y BODY z` and `GET USER MEMORY` —
//! neither exists (the real form is `SEND MAIL to, subject, body, attachments`
//! with four positional arguments, and the memory keyword is `GET BOT MEMORY`),
//! so the generated `.bas` could not compile. This module renders the catalog
//! plus the exact calling convention of the keywords a generated automation
//! realistically uses; anything not listed must not be emitted.

use super::get_unavailable_keywords;
#[cfg(test)]
use super::get_all_keywords;

/// `(keyword, signature)` for the keywords worth generating. Kept short on
/// purpose: a long, wrong list is worse than a short, right one, and the
/// instruction below forbids anything outside this list.
const SIGNATURES: &[(&str, &str)] = &[
    ("TALK", r#"TALK "text""#),
    ("PRINT", r#"PRINT value"#),
    ("SET", r#"SET name = expression"#),
    ("GET", r#"GET FROM table WHERE condition"#),
    ("SAVE", r#"SAVE "table", #{ id: id, name: name }"#),
    ("SAVE FROM UNSTRUCTURED", r#"SAVE FROM UNSTRUCTURED "table", "free text""#),
    ("FIND", r#"FIND "table", "field=value""#),
    ("FIRST", r#"FIRST(list)"#),
    ("LAST", r#"LAST(list)"#),
    ("COUNT", r#"COUNT(list)"#),
    ("FILTER", r#"FILTER(array, condition)"#),
    ("GROUP BY", r#"GROUP BY list, "field""#),
    ("AGGREGATE", r#"AGGREGATE "SUM", list, "field""#),
    ("FORMAT", r#"FORMAT "template {0} {1}", a, b"#),
    ("SPLIT", r#"SPLIT("text", ",")"#),
    ("TRIM", r#"TRIM("text")"#),
    ("UPPER", r#"UPPER("text")"#),
    ("LCASE", r#"LCASE("text")"#),
    ("UCASE", r#"UCASE("text")"#),
    ("LEN", r#"LEN(text)"#),
    ("INSTR", r#"INSTR(text, "needle")"#),
    ("REPLACE", r#"REPLACE(text, "from", "to")"#),
    ("LEFT", r#"LEFT(text, 10)"#),
    ("STR", r#"STR(value)"#),
    ("TODAY", "TODAY (a map: TODAY.year, TODAY.month)"),
    ("NOW", "NOW"),
    ("WAIT", "WAIT seconds"),
    ("CREATE FILE", r#"CREATE FILE "path" WITH content"#),
    ("WRITE", r#"WRITE "path", content"#),
    ("READ", r#"content = READ "path""#),
    ("READ TEXT", r#"text = READ TEXT "inbox/report.pdf""#),
    ("DELETE FILE", r#"DELETE FILE "path""#),
    ("MOVE", r#"MOVE "old/path", "new/path""#),
    ("COPY", r#"COPY "from", "to""#),
    ("LIST", r#"LIST "folder""#),
    ("UPLOAD", r#"UPLOAD data, "path""#),
    ("DOWNLOAD", r#"DOWNLOAD "url", "path""#),
    ("POST", r#"response = POST "url", data"#),
    ("PUT", r#"response = PUT "url", data"#),
    ("PATCH", r#"response = PATCH "url", data"#),
    ("DELETE HTTP", r#"DELETE HTTP "url""#),
    ("SEND MAIL", r#"SEND MAIL "to@x.com", "subject", "body", "attachments""#),
    ("SEND SMS", r#"SEND SMS "+5511999999999", "text""#),
    ("SEND TO", r#"SEND TO "target", "text""#),
    (
        "BROADCAST",
        r#"BROADCAST "message" TO recipients  ' recipients must be a list"#,
    ),
    ("SET BOT MEMORY", r#"SET BOT MEMORY "key" = value"#),
    ("GET BOT MEMORY", r#"value = GET BOT MEMORY "key""#),
    ("SET BOT REFLECTION", r#"SET BOT REFLECTION true"#),
    ("REFLECT ON", r#"summary = REFLECT ON "session""#),
    ("GET REFLECTION INSIGHTS", r#"insights = GET REFLECTION INSIGHTS()"#),
    ("SET CONTEXT", r#"SET CONTEXT "key" = value"#),
    ("REMEMBER", r#"REMEMBER "key" = value"#),
    ("RECALL", r#"value = RECALL "key""#),
    ("USE TOOL", r#"USE TOOL "tool_name""#),
    ("CLEAR TOOLS", "CLEAR TOOLS"),
    ("USE KB", r#"USE KB "knowledge_base""#),
    ("CLEAR KB", "CLEAR KB"),
    ("ADD SUGGESTION", r#"ADD SUGGESTION "reply the user can tap""#),
    ("CLEAR SUGGESTIONS", "CLEAR SUGGESTIONS"),
    ("DESCRIBE IMAGE", r#"text = DESCRIBE IMAGE "inbox/x.jpg""#),
    ("DESCRIBE VIDEO", r#"text = DESCRIBE VIDEO "inbox/x.mp4""#),
    ("SPEECH TO TEXT", r#"text = SPEECH TO TEXT "inbox/x.ogg""#),
    ("LLM", r#"answer = LLM "prompt""#),
    ("CREATE TASK", r#"CREATE TASK "title", "assignee", "due", project"#),
    ("TRANSFER TO HUMAN", "TRANSFER TO HUMAN"),
    ("RETURN", "RETURN  (stops the tool; optional value: RETURN expression)"),
];

/// File-level declarations consumed by the compiler, never executed by Rhai.
/// They are deliberately outside `SIGNATURES` so the executable command list
/// cannot teach a model to call them as runtime statements.
const DIRECTIVES: &[(&str, &str)] = &[
    ("SET SCHEDULE", r#"SET SCHEDULE "0 9 * * 1""#),
    ("ON EVENT", r#"ON EVENT "media_uploaded""#),
    ("ON UPDATE OF", r#"ON UPDATE OF "table""#),
    ("WEBHOOK", r#"WEBHOOK "https://example.test/hook""#),
    ("USE WEBSITE", r#"USE WEBSITE "https://example.test""#),
];

/// Signature for a keyword, when one is known.
pub fn signature_of(keyword: &str) -> Option<&'static str> {
    SIGNATURES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(keyword))
        .map(|(_, signature)| *signature)
}

/// The generator reference: the closed catalog with the calling convention of
/// every keyword that has one. A name without a signature has no proven form,
/// so the model must not emit it; compiler directives are listed separately as
/// file-level declarations, never as executable statements.
pub fn basic_keyword_reference() -> String {
    let mut out = String::from("## BASIC reference\n\n### Keywords with signatures (use exactly this form)\n");
    for (_, signature) in SIGNATURES {
        out.push_str(&format!("- {signature}\n"));
    }
    out.push_str(
        "\nAnything not written above is unavailable: do not invent a keyword, an \
         argument name or an argument order. There is no `EXIT` and no \
         `SEND MAIL TO … SUBJECT …` form.\n",
    );
    out.push_str(
        "\n### Compiler directives (file-level declarations, not runtime statements)\n\
         These lines are consumed while the tool is compiled. Never treat them as \
         executable calls:\n",
    );
    for (_, form) in DIRECTIVES {
        out.push_str(&format!("- {form}\n"));
    }
    out.push_str("\n### Full keyword catalog (closed set)\n");
    // The generated catalog is the verified set: `scripts/check_basic_bindings.py`
    // fails when an advertised spelling has no exact parser or dispatch binding.
    // The runtime `get_all_keywords()` list is checked against it in the tests.
    let mut keywords: Vec<String> = super::basic_bindings::active()
        .into_iter()
        .map(str::to_string)
        .collect();
    keywords.sort();
    keywords.dedup();
    for chunk in keywords.chunks(6) {
        out.push_str("- ");
        out.push_str(&chunk.join(", "));
        out.push('\n');
    }
    out.push_str(
        "\n### Control flow\n- `IF condition THEN` … `ELSE` … `END IF`\n\
         - `FOR EACH item IN list` … `NEXT`\n\
         - `WHILE condition` … `WEND`\n\
         - `SWITCH value` / `CASE \"a\"` / `DEFAULT` / `END SWITCH`\n\
         - `ON ERROR RESUME NEXT` … `IF ERROR THEN` … `CLEAR ERROR` … `ON ERROR GOTO 0`\n\
         - `CALL \"procedure\"` to call another script of the bot\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_carries_signatures_and_the_closed_set() {
        let reference = basic_keyword_reference();
        assert!(reference.contains("SEND MAIL \"to@x.com\""));
        assert!(reference.contains("CREATE FILE \"path\" WITH content"));
        assert!(reference.contains("ON EVENT \"media_uploaded\""));
        assert!(
            !reference.contains("ON EVENT \"media_uploaded\" CALL"),
            "the event declaration must not name a tool"
        );
        // The catalog itself is still exposed…
        assert!(reference.contains("CLASSIFY") || reference.contains("DESCRIBE"));
        // …and the anti-invention rule is stated.
        assert!(reference.contains("do not invent a keyword"));
    }

    #[test]
    fn media_filing_keywords_carry_their_real_forms() {
        let reference = basic_keyword_reference();
        // The perception verbs a classify-and-file tool needs, in the form the
        // runtime rewrites to a function call.
        assert!(reference.contains("DESCRIBE IMAGE"));
        assert!(reference.contains("SPEECH TO TEXT"));
        assert!(reference.contains("DESCRIBE VIDEO"));
        assert!(reference.contains("READ TEXT"));
        // Closed-set decision, lowercase helper and early exit.
        assert!(reference.contains("answer = LLM \"prompt\""));
        assert!(reference.contains("LCASE(\"text\")"));
        assert!(reference.contains("RETURN"));
        // Phantom file forms stay out: the runtime registers READ, WRITE and
        // LIST with a single argument, so telling the model the multi-word
        // versions existed produced scripts that could not compile.
        for phantom in ["READ FILE", "WRITE FILE", "LIST FILES", "GET FILE"] {
            assert!(!reference.contains(phantom), "catalog lists {phantom}, which does not exist");
        }
    }

    #[test]
    fn http_sms_and_save_signatures_are_the_registered_forms() {
        let reference = basic_keyword_reference();
        // POST/PUT take URL and data as two comma-separated arguments; the
        // `VERB HTTP "url" WITH data` forms have no registration (#3560).
        assert!(reference.contains("response = POST \"url\", data"));
        assert!(reference.contains("response = PUT \"url\", data"));
        assert!(reference.contains("DELETE HTTP \"url\""));
        // SMS is one comma-separated pair, not `SEND SMS TO … MESSAGE …` (#3561).
        assert!(reference.contains("SEND SMS \"+5511999999999\", \"text\""));
        // The bare spelling is not advertised as a callable signature.
        assert!(!reference.contains("\n- SMS "), "reference teaches bare SMS");
        assert!(!reference.contains("\n- SMS\"") && !reference.contains("\n- SMS("));
        // SAVE takes the table and a record map; `SAVE record TO table` is not a
        // form the compiler accepts, and the unstructured verb is separate (#3562).
        assert!(reference.contains("SAVE \"table\", #{ id: id, name: name }"));
        assert!(reference.contains("SAVE FROM UNSTRUCTURED \"table\""));
        for phantom in [
            "POST HTTP",
            "PUT HTTP",
            "GET HTTP",
            "SEND SMS TO",
            "SAVE record TO table",
        ] {
            assert!(
                !reference.contains(phantom),
                "reference teaches {phantom}, which has no handler"
            );
        }
    }

    #[test]
    fn reflection_forms_are_taught_but_short_labels_are_not() {
        // `BOT REFLECTION` is only a label: the registered commands are the
        // three forms below, so the model must see those and never the label
        // as a callable verb (#3564).
        let reference = basic_keyword_reference();
        assert!(reference.contains("SET BOT REFLECTION true"));
        assert!(reference.contains("summary = REFLECT ON \"session\""));
        assert!(reference.contains("insights = GET REFLECTION INSIGHTS()"));
        assert!(signature_of("BOT REFLECTION").is_none());
        assert!(signature_of("USER FACTS").is_none());
        assert!(!taught_as_statement(&reference, "BOT REFLECTION"));
        assert!(!taught_as_statement(&reference, "USER FACTS"));
    }

    #[test]
    fn directives_are_not_executable_signatures() {
        // `SET SCHEDULE`, `ON EVENT`, `WEBHOOK`, `ON UPDATE OF` and
        // `USE WEBSITE` are consumed by the compiler; teaching them as runtime
        // statements produced calls with no dispatch.
        for (name, _) in DIRECTIVES {
            assert!(signature_of(name).is_none(), "directive '{name}' has a signature");
        }
        let reference = basic_keyword_reference();
        assert!(reference.contains("Compiler directives"));
        assert!(reference.contains("Never treat them as executable calls"));
    }

    #[test]
    fn signature_lookup_is_case_insensitive() {
        assert!(signature_of("send mail").is_some());
        assert!(signature_of("Send Mail").is_some());
        assert!(signature_of("NOT A KEYWORD").is_none());
    }

    #[test]
    fn every_signature_names_a_real_catalog_keyword() {
        // Exact equality: a prefix match is how `GET` looked implemented while
        // only `GET FROM …` existed, so the reference taught a form that could
        // not compile. A signature must name a catalog row, not start one.
        let catalog: Vec<String> = get_all_keywords().iter().map(|k| k.to_lowercase()).collect();
        for (name, _) in SIGNATURES {
            let lowered = name.to_lowercase();
            assert!(
                catalog.iter().any(|k| k == &lowered),
                "signature for unknown keyword '{name}'"
            );
        }
    }

    #[test]
    fn catalog_rows_are_unique() {
        // A duplicate row is noise in the model prompt and hides which binding
        // owns the spelling. `get_all_keywords()` must stay a true set.
        let mut seen = std::collections::HashSet::new();
        for name in get_all_keywords() {
            assert!(seen.insert(name.to_uppercase()), "duplicate catalog row '{name}'");
        }
    }

    #[test]
    fn generated_catalog_covers_every_advertised_row() {
        // `basic_bindings.rs` is generated from the exact parser/dispatch
        // bindings. If it disagrees with the hand-written catalog, the model
        // context is either teaching a phantom or hiding a real keyword.
        let generated: Vec<String> = super::super::basic_bindings::all_names()
            .into_iter()
            .map(str::to_uppercase)
            .collect();
        for name in get_all_keywords() {
            assert!(
                generated.iter().any(|candidate| candidate == &name.to_uppercase()),
                "catalog row '{name}' has no generated verified binding"
            );
        }
    }

    /// True when `name` is taught as a statement of its own. A longer
    /// statement that merely contains the words (e.g. `SET BOT REFLECTION`
    /// for the retired label `BOT REFLECTION`) is not an alias.
    fn taught_as_statement(reference: &str, name: &str) -> bool {
        reference.lines().any(|line| {
            let line = line.trim_start_matches("- ").trim();
            line.len() >= name.len()
                && line[..name.len()].eq_ignore_ascii_case(name)
                && line[name.len()..]
                    .chars()
                    .next()
                    .map_or(true, |next| next == ' ' || next == '(' || next == '"')
        })
    }

    #[test]
    fn unavailable_verbs_are_never_advertised() {
        // The catalog is the closed set the model may emit. A verb that has no
        // registration belongs in `get_unavailable_keywords()`, never here.
        let catalog: Vec<String> = get_all_keywords()
            .iter()
            .map(|k| k.to_lowercase())
            .collect();
        let reference = basic_keyword_reference();
        let mut seen = std::collections::HashSet::new();
        for (name, alternative) in get_unavailable_keywords() {
            let lowered = name.to_lowercase();
            assert!(!alternative.is_empty(), "'{name}' needs an alternative");
            assert!(seen.insert(lowered.clone()), "'{name}' is listed twice");
            assert!(
                !catalog.iter().any(|k| k == &lowered),
                "unavailable verb '{name}' must not be in the catalog"
            );
            assert!(
                !taught_as_statement(&reference, name),
                "the generator reference advertises unavailable verb '{name}'"
            );
            assert!(
                signature_of(name).is_none(),
                "unavailable verb '{name}' must not teach a signature"
            );
        }
    }
}
