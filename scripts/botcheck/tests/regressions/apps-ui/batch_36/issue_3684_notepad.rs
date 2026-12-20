use super::support::{require_match, suite};

#[test]
fn notepad_command_bar_wraps_between_phone_and_desktop() {
    let css = suite("notepad/notepad.css");
    require_match(
        &css,
        r"(?s)@media\s*\(max-width:\s*900px\)\s*\{.*?\.gb-notepad-bar\s*\{[^}]*flex-wrap:\s*wrap",
        "the command bar wraps from 900px so secondary controls stay on screen",
    );
    require_match(
        &css,
        r"(?s)@media\s*\(max-width:\s*900px\)\s*\{.*?\.gb-notepad-select\s*\{[^}]*max-width:\s*none",
        "the filename select shares the wrapped row",
    );
    require_match(
        &css,
        r"\.gb-notepad-text\s*\{[^}]*font-family:\s*var\(--id-font-mono\)",
        "the writing surface keeps plain monospace text",
    );
}
