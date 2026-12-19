use super::support::{read_root_file, repo_root, Checker};

pub fn run(c: &mut Checker) {
    // Rust-only gate, checked statically.
    let root = repo_root();
    let gate = read_root_file(&root, "botserver/src/core/bot/tool_authority.rs");
    let direct = read_root_file(&root, "botserver/src/core/bot/pipeline/tool_exec/direct.rs");
    let script = read_root_file(&root, "botserver/src/core/bot/pipeline/tool_exec/script.rs");
    let legacy = read_root_file(&root, "botserver/src/core/bot/ws/stream/tool_call.rs");
    let code_exec =
        read_root_file(&root, "botserver/src/core/bot/pipeline/tool_exec/code_exec/gate.rs");
    c.check(
        gate.contains("tool_action_is_authorized"),
        "the shared gate declares the authority decision",
    );
    c.check(
        gate.contains("NotAssociated") && gate.contains("NoScript"),
        "the gate distinguishes missing association from a missing script",
    );
    let assoc_pos = gate.find("if !associated_with_session").map(|v| v as isize).unwrap_or(-1);
    let script_pos = gate.find("if !script_present").map(|v| v as isize).unwrap_or(-1);
    c.check(
        assoc_pos < script_pos,
        "the gate checks association before the script",
    );
    for (name, src) in [
        ("direct", direct.as_str()),
        ("script", script.as_str()),
        ("legacy ws", legacy.as_str()),
    ] {
        c.check(
            src.contains("tool_action_is_authorized"),
            &format!("{name} path calls the shared gate"),
        );
        let a = src
            .find("is_tool_associated_with_session")
            .map(|v| v as isize)
            .unwrap_or(-1);
        let b = src
            .find("tool_action_is_authorized")
            .map(|v| v as isize)
            .unwrap_or(-1);
        c.check(
            a < b && a >= 0 && b >= 0,
            &format!("{name} path decides with the session association"),
        );
    }
    c.check(
        legacy.contains("#3574"),
        "the legacy ws path names the #3574 decision",
    );
    c.check(
        code_exec.contains("is_tool_associated_with_session"),
        "generated code execution reuses the same session association",
    );
}
