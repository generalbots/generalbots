use super::support::{read, require_match};

#[test]
fn source_control_mobile_css_stacks_at_900px() {
    let css = read("botui/ui/suite/vibe/vibe-dialogs-git.css");
    require_match(
        &css,
        r"\.vibe-dialog\.vibe-dialog-toolwindow\.vibe-git-dialog\s*\{[^}]*flex-direction:\s*column",
        "Git tool window forces a column",
    );
    require_match(
        &css,
        r"\.vibe-git-shell\s*\{[^}]*min-width:\s*0",
        "Git shell can shrink inside containing window",
    );
    require_match(
        &css,
        r"@media\s*\(max-width:\s*900px\)",
        "compact layout covers tablet widths",
    );
    require_match(
        &css,
        r"@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-dialog\.vibe-git-dialog\s*\{[^}]*min-width:\s*0",
        "compact rule covers floating mobile dialog",
    );
    require_match(
        &css,
        r"@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-shell\s*\{[^}]*flex-direction:\s*column",
        "compact widths stack review and commit panes",
    );
    require_match(
        &css,
        r"@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-commit-panel\s*\{[^}]*width:\s*100%",
        "commit panel spans compact pane",
    );
    require_match(
        &css,
        r"@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-btnrow\s+\.vibe-btn,[\s\S]*?min-height:\s*44px",
        "compact commit actions keep 44px touch targets",
    );
}
