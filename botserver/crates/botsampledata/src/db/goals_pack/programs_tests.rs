//! Offline proof that the clothing-retailer pack's AutoTask half is loadable
//! (#3229).
//!
//! Two things are checked, both without a database and without a running
//! server:
//!
//! 1. **The binding is complete.** Every launch focus in the pack has exactly
//!    one AutoTask, its `program_ref` is the canonical `tool:{name}` form
//!    (#3224), and a `{name}.bas` file with that name ships in the pack's
//!    `.gbdialog`. The demo bot also associates each program in `start.bas`: a
//!    tool the session does not `USE` is refused by the tool gate, so a chip
//!    that calls it would fail at runtime while the file looked fine.
//! 2. **Every program passes the compiler front end.** The files are BASIC, so
//!    they are read through `botbasic_compiler` — the same transform chain
//!    `preprocess_basic` runs before Rhai compiles the script — and the tool
//!    header is parsed by `BasicCompiler::manifest_json`, the function that
//!    produces each tool's MCP manifest. A construct the front end did not
//!    consume (an `END IF`, a `NEXT`, a `BEGIN TALK`) would fail at compile
//!    time in the server; here it fails the test.
//!
//! What this test cannot do, and says so instead of pretending: the two steps
//! of `preprocess_basic` that need a database (`convert_save_statements` and
//! the `SET SCHEDULE`/`WEBHOOK` registration) are not executed, and the final
//! Rhai parse needs the runtime keyword registrations (which need the live
//! `AppState`). A green test therefore proves the pack is well-formed bot
//! material; only a live run proves it produces the check-in.

use std::path::PathBuf;

use botautotask::program::ProgramName;
use botbasic_compiler::{blocks, goto_transform, syntax_transforms, BasicCompiler};

use super::*;

/// BASIC-only constructs the front end must consume before Rhai sees the
/// script. A survivor is a compile error in the server, not a style nit.
const TWO_WORD_CONSTRUCTS: [&str; 6] = [
    "END IF",
    "END SELECT",
    "SELECT CASE",
    "FOR EACH",
    "BEGIN TALK",
    "END TALK",
];

/// Single-word constructs that must not survive as a statement.
const SINGLE_WORD_CONSTRUCTS: [&str; 5] = ["THEN", "ENDIF", "WEND", "NEXT", "NENDIF"];

/// Root of the repository (this crate is `botserver/crates/botsampledata`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The pack shipped in git, not the copy a runtime materializes into Drive.
fn dialog_dir() -> PathBuf {
    repo_root()
        .join("bottemplates")
        .join("clothing-retailer")
        .join("clothing-retailer.gbai")
        .join("clothing-retailer.gbdialog")
}

fn bot_dir() -> PathBuf {
    repo_root()
        .join("bottemplates")
        .join("clothing-retailer")
        .join("clothing-retailer.gbai")
        .join("clothing-retailer.gbot")
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Every `{name}.bas` in the pack, sorted, so the assertion order is stable.
fn program_files() -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(dialog_dir())
        .unwrap_or_else(|error| panic!("cannot list {}: {error}", dialog_dir().display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|extension| extension.to_str()) == Some("bas"))
        .map(|path| {
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            (stem, path)
        })
        .collect();
    files.sort();
    files
}

/// The transform chain of `preprocess_basic`, in the same order, minus the two
/// steps that open a database connection.
fn front_end(source: &str) -> String {
    let source = if goto_transform::has_goto_constructs(source) {
        goto_transform::transform_goto(source)
    } else {
        source.to_string()
    };
    let source = syntax_transforms::preprocess_llm_keyword(&source);
    let source = strip_metadata_lines(&source);
    let source = blocks::convert_begin_blocks(&source);
    let source = syntax_transforms::convert_multiword_keywords(&source);
    let source = syntax_transforms::convert_while_wend_syntax(&source);
    let source = syntax_transforms::predeclare_variables(&source);
    let source = syntax_transforms::convert_if_then_syntax(&source);
    let source = syntax_transforms::convert_select_case_syntax(&source);
    syntax_transforms::convert_keywords_to_lowercase(&source)
}

/// `PARAM`/`DESCRIPTION` are compile-time metadata; the compiler drops them
/// before writing the `.ast`. Mirrors the private helper in the server.
fn strip_metadata_lines(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let upper = line.trim_start().to_uppercase();
        if upper.starts_with("PARAM ") || upper.starts_with("DESCRIPTION ") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The code of one line with string literals removed, so a sentence inside a
/// `TALK` text never looks like a keyword.
fn code_without_literals(line: &str) -> String {
    line.split('"')
        .enumerate()
        .filter(|(index, _)| index % 2 == 0)
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A full-line comment in the dialect (`'`, `//` or `REM`). Prose is not code:
/// a comment that mentions "the next checkpoint" must never read as a keyword.
fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with('\'')
        || trimmed.starts_with("//")
        || trimmed.to_uppercase().starts_with("REM ")
}

/// The script with comments and string literals removed, so delimiters are
/// counted from code only.
fn code_only(script: &str) -> String {
    let mut code = String::with_capacity(script.len());
    for line in script.lines() {
        if is_comment(line) {
            continue;
        }
        code.push_str(&code_without_literals(line));
        code.push('\n');
    }
    code
}

fn words(code: &str) -> Vec<String> {
    code.split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_uppercase)
        .collect()
}

#[test]
fn every_pack_focus_has_exactly_one_bound_program() {
    let pack = clothing_retailer_pack();
    assert_eq!(validate_programs(&pack), Ok(()));

    for program in &PACK_PROGRAMS {
        let parsed = ProgramName::parse(program.program_ref).unwrap_or_else(|error| {
            panic!(
                "{} is not a repo program reference: {error}",
                program.program_ref
            )
        });
        assert_eq!(
            parsed.program_ref(),
            program.program_ref,
            "{} is not the canonical tool: form a run stores",
            program.program_ref
        );

        let file = dialog_dir().join(parsed.relative_path());
        assert!(
            file.is_file(),
            "{} binds {} but {} does not ship",
            program.focus.label(),
            program.program_ref,
            file.display()
        );

        let objective = pack
            .objectives
            .iter()
            .find(|objective| objective.focus == program.focus)
            .unwrap_or_else(|| panic!("focus {} has no objective", program.focus.label()));
        assert!(
            objective
                .key_results
                .iter()
                .any(|key_result| key_result.title == program.key_result),
            "{} writes '{}', which the {} objective does not carry",
            program.program_ref,
            program.key_result,
            program.focus.label()
        );
    }
}

#[test]
fn every_pack_program_passes_the_compiler_front_end() {
    let files = program_files();
    assert!(
        files.len() >= 8,
        "the pack ships 8 programs; only {} were found in {}",
        files.len(),
        dialog_dir().display()
    );

    for (stem, path) in files {
        let source = read(&path);
        let script = front_end(&source);

        for (index, line) in script.lines().enumerate() {
            if is_comment(line) {
                continue;
            }
            let code = code_without_literals(line);
            let normalized = code
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_uppercase();
            for construct in TWO_WORD_CONSTRUCTS {
                assert!(
                    !normalized.contains(construct),
                    "{stem}.bas:{}: '{construct}' survived the compiler front end: {line}",
                    index + 1
                );
            }
            let tokens = words(&code);
            for construct in SINGLE_WORD_CONSTRUCTS {
                assert!(
                    !tokens.iter().any(|token| token == construct),
                    "{stem}.bas:{}: '{construct}' survived the compiler front end: {line}",
                    index + 1
                );
            }
        }

        for (open, close, what) in [('{', '}', "brace"), ('(', ')', "parenthesis")] {
            let opened = code_only(&script).matches(open).count();
            let closed = code_only(&script).matches(close).count();
            assert_eq!(
                opened, closed,
                "{stem}.bas: unbalanced {what} after the front end ({opened} '{open}' vs {closed} '{close}')"
            );
        }
    }
}

#[test]
fn every_pack_program_declares_a_parseable_tool_header() {
    let files = program_files();
    for (stem, path) in files {
        let source = read(&path);
        let manifest = BasicCompiler::manifest_json(&source, &path.to_string_lossy())
            .unwrap_or_else(|error| {
                panic!("{stem}.bas: the compiler refused the tool header: {error}")
            });
        let manifest: serde_json::Value = serde_json::from_str(&manifest)
            .unwrap_or_else(|error| panic!("{stem}.bas: the tool manifest is not JSON: {error}"));

        assert_eq!(
            manifest.get("name").and_then(|name| name.as_str()),
            Some(stem.as_str()),
            "{stem}.bas: the manifest names another tool"
        );

        // `start` runs once per session and `tables` is parsed at compile
        // time; neither is a model-facing tool, so neither carries a
        // DESCRIPTION. Every other program must.
        if stem == "start" || stem == "tables" {
            continue;
        }
        let description = manifest
            .get("description")
            .and_then(|description| description.as_str())
            .unwrap_or_default();
        assert!(
            !description.trim().is_empty(),
            "{stem}.bas: no DESCRIPTION, so the model sees a nameless tool"
        );
    }
}

#[test]
fn the_approval_tool_declares_its_id_parameter() {
    // The approval gate is only usable if its argument reaches the model, so
    // the `PARAM id AS STRING LIKE …` line must survive the compiler parse.
    let path = dialog_dir().join("approve-post.bas");
    let manifest = BasicCompiler::manifest_json(&read(&path), &path.to_string_lossy())
        .expect("approve-post.bas must produce a tool manifest");
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest).expect("the manifest must be JSON");
    let properties = manifest
        .get("input_schema")
        .and_then(|schema| schema.get("properties"))
        .and_then(|properties| properties.as_object())
        .cloned()
        .unwrap_or_default();
    assert!(
        properties.contains_key("id"),
        "approve-post.bas does not declare the id parameter: {manifest}"
    );
}

#[test]
fn pack_programs_never_declare_their_own_schedule() {
    // #3225: the run owns the cron. A SET SCHEDULE in a program would register
    // a second trigger for the same code and drift from the goal's schedule.
    for (stem, path) in program_files() {
        let source = read(&path);
        let code = source
            .lines()
            .filter(|line| !is_comment(line))
            .collect::<Vec<_>>()
            .join("\n")
            .to_uppercase();
        assert!(
            !code.contains("SET SCHEDULE"),
            "{stem}.bas declares SET SCHEDULE; the goal run owns the schedule"
        );
    }
}

#[test]
fn the_demo_bot_associates_every_bound_program() {
    let start = read(&dialog_dir().join("start.bas")).to_uppercase();
    for program in &PACK_PROGRAMS {
        let name = program.tool_name().unwrap_or_default();
        assert!(
            start.contains(&format!("USE TOOL \"{}\"", name.to_uppercase())),
            "start.bas does not USE TOOL \"{name}\"; the tool gate refuses an unassociated tool"
        );
    }
}

#[test]
fn every_demo_suggestion_names_an_associated_pack_tool() {
    // A suggestion chip bypasses the model and invokes the named tool
    // directly. Keep the visible demo flow behind the same association gate
    // as ordinary tool calls, so a renamed or removed tool cannot produce a
    // dead button in a fresh organization.
    let start = read(&dialog_dir().join("start.bas"));
    // Interactive helpers such as seed-demo are registered in start.bas
    // alongside scheduled programs. Check registration before each button.
    let mut associated = std::collections::BTreeSet::new();
    let mut suggestions = std::collections::BTreeSet::new();

    for line in start.lines() {
        if let Some(tool) = line.trim().strip_prefix("USE TOOL ") {
            let name = tool.trim_matches('"').to_ascii_lowercase();
            assert!(dialog_dir().join(format!("{name}.bas")).is_file(),
                "registered tool {name} has no implementation");
            associated.insert(name);
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("ADD SUGGESTION TOOL ") else {
            continue;
        };
        let Some(name) = rest
            .strip_prefix('"')
            .and_then(|value| value.split('"').next())
        else {
            panic!("malformed suggestion tool declaration: {line}");
        };
        let name = name.to_ascii_lowercase();
        assert!(
            suggestions.insert(name.clone()),
            "duplicate suggestion for tool {name}"
        );
        assert!(
            associated.contains(&name) && dialog_dir().join(format!("{name}.bas")).is_file(),
            "suggestion references unassociated or missing tool {name}"
        );
    }

    assert!(
        !suggestions.is_empty(),
        "the demo must ship a usable suggestion"
    );
}

#[test]
fn the_demo_bot_ships_the_prompts_that_make_its_tools_run() {
    // A missing PROMPT-{CHANNEL}.md silently falls back to the generic prompt:
    // no error is logged and the tools stop being called.
    for prompt in ["PROMPT-WEB.md", "PROMPT-WHATSAPP.md", "config.csv"] {
        let path = bot_dir().join(prompt);
        assert!(path.is_file(), "the pack does not ship {}", path.display());
        assert!(
            !read(&path).trim().is_empty(),
            "{} is empty",
            path.display()
        );
    }
}
