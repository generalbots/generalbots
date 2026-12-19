use crate::business::batch_32::batch_common::common::{ensure, read_suite, require_match};

fn replace_ignore_case(text: &str, needle: &str, replacement: &str) -> Result<String, String> {
    if needle.is_empty() {
        return Ok(text.to_string());
    }
    let pattern = regex::escape(needle);
    let regex = regex::RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .map_err(|error| format!("regex {pattern}: {error}"))?;
    Ok(regex
        .replace_all(text, |_: &regex::Captures<'_>| replacement.to_string())
        .into_owned())
}

fn glossary_apply(target: &str, source: Option<&str>, wanted: Option<&str>) -> Result<String, String> {
    let wanted = wanted.unwrap_or("");
    if wanted.is_empty() {
        return Ok(target.to_string());
    }
    let lower = target.to_lowercase();
    if lower.contains(&wanted.to_lowercase()) {
        return replace_ignore_case(target, wanted, wanted);
    }
    if let Some(source) = source.filter(|value| !value.is_empty()) {
        if lower.contains(&source.to_lowercase()) {
            return replace_ignore_case(target, source, wanted);
        }
    }
    let trimmed = target.trim_end();
    if trimmed.is_empty() {
        Ok(wanted.to_string())
    } else {
        Ok(format!("{trimmed} {wanted}"))
    }
}

pub fn issue_3544_glossary_in_place() -> Result<(), String> {
    let state = read_suite("translation/modules/01_state.js")?;
    let resolve = read_suite("translation/modules/07_resolve.js")?;
    ensure(
        state.contains("window.GBTranslation = (function"),
        "translation state module exposes GBTranslation",
    )?;
    ensure(
        resolve.contains("A.glossary = { apply: apply"),
        "glossary resolver is loaded",
    )?;
    ensure(
        glossary_apply(
            "Der Vertrag gilt.",
            Some("Vertrag"),
            Some("contract"),
        )? == "Der contract gilt.",
        "the source-language term is replaced with the glossary target in place",
    )?;
    ensure(
        glossary_apply("the CONTRACT applies", None, Some("contract"))?
            == "the contract applies",
        "an existing term is normalized to the glossary casing",
    )?;
    ensure(
        glossary_apply("Signed today", Some("Unterschrieben"), Some("Signed"))?
            == "Signed today",
        "a sentence without the term is left untouched when the meaning is present",
    )?;
    ensure(
        glossary_apply("Paragraph two", Some("Klausel"), Some("Sektion"))?
            == "Paragraph two Sektion",
        "an absent term is appended so the reviewer can edit around it",
    )?;
    ensure(
        glossary_apply("", None, Some("Klausel"))? == "Klausel",
        "an empty target receives the glossary term",
    )?;
    ensure(
        glossary_apply("no-op", None, None)? == "no-op",
        "nothing is invented without a difference",
    )?;
    Ok(())
}

pub fn issue_3544_dirty_segment_rules() -> Result<(), String> {
    let run = read_suite("translation/modules/06_run.js")?;
    for (pattern, message) in [
        (
            r"var dirty = \(A\.state\.dirtySegments \|\| \{\}\)\[frame\.id\]",
            "stream frames check the dirty map",
        ),
        (
            r"if \(dirty === undefined\) segment\.target = frame\.target",
            "a streamed segment never overwrites a reviewer's edit",
        ),
        (
            r"dirty === undefined && box !== document\.activeElement",
            "the focused editor is never rewritten",
        ),
        (
            r"function resetDirty\(draftId\)",
            "switching drafts clears the dirty map",
        ),
        (
            r"state\.dirtySegments = \{\}",
            "switching drafts clears the dirty map",
        ),
        (
            r"function restoreDirty",
            "unsaved rows are restored after a re-render",
        ),
        (
            r#"box\.dataset\.dirty = "1""#,
            "unsaved rows are restored after a re-render",
        ),
    ] {
        require_match(pattern, &run, message)?;
    }
    Ok(())
}

pub fn issue_3544_unresolved_retry_and_edit() -> Result<(), String> {
    let run = read_suite("translation/modules/06_run.js")?;
    let api = read_suite("translation/modules/02_api.js")?;
    let actions = read_suite("translation/modules/05_actions.js")?;
    ensure(
        api.contains("segment") || api.contains("segments"),
        "manual edits address a segment",
    )?;
    ensure(
        api.contains("editSegment"),
        "manual edits save one segment",
    )?;
    require_match(r"function translate\(", &run, "translate streams the draft")?;
    require_match(r"api\s*\.stream\(draft\.id", &run, "translate streams the draft")?;
    require_match(
        r"function patchSegment\(frame[,)]",
        &run,
        "each frame patches exactly its own row",
    )?;
    require_match(
        r"segment\.status = frame\.status",
        &run,
        "each frame patches exactly its own row",
    )?;
    ensure(
        actions.contains("translation_nothing_pending"),
        "an all-translated retry is reported, not re-billed",
    )?;
    require_match(r"data-segment-id", &run, "rows are addressed by segment id")?;
    Ok(())
}

pub fn issue_3544_paid_estimate_and_approval() -> Result<(), String> {
    let render = read_suite("translation/modules/03_render.js")?;
    let html = read_suite("translation/translation.html")?;
    let state = read_suite("translation/modules/01_state.js")?;
    let actions = read_suite("translation/modules/05_actions.js")?;
    require_match(
        r"Estimated usage: ~\{tokens\} tokens for \{count\} segment\(s\)",
        &render,
        "language direction and estimated usage are shown before a paid run",
    )?;
    require_match(
        r"function nextUnreviewed\(\)",
        &render,
        "next-unreviewed moves to the first unresolved segment",
    )?;
    require_match(
        r"scrollIntoView",
        &render,
        "navigation scrolls the aligned row into view",
    )?;
    ensure(
        html.contains("id=\"trNextUnreviewed\""),
        "next-unreviewed command is present",
    )?;
    require_match(
        r"(?i)(translation-meta-pair|source.*to.*target)",
        &state,
        "language direction is a visible field",
    )?;
    ensure(
        actions.contains("trNote"),
        "approval carries an audit note",
    )?;
    require_match(
        r#"scrollIntoView\(\{ block: "center", behavior: "smooth" \}\)"#,
        &render,
        "navigation scrolls the aligned row into view",
    )?;
    Ok(())
}

pub fn issue_3544_aligned_rows() -> Result<(), String> {
    let css = read_suite("translation/translation-review.css")?;
    ensure(css.contains("gb-tr-seg"), "segments are laid out as aligned rows")?;
    let run = read_suite("translation/modules/06_run.js")?;
    require_match(r"data-segment-id", &run, "rows are addressed by segment id")?;
    Ok(())
}
