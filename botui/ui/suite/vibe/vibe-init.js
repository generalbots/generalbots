function handleVibeSubmit(e) {
e.preventDefault();
var input = document.getElementById("vibeChatInput");
if (!input) return;
var text = input.value.trim();
if (!text) return;
input.value = "";

vibeAddMsg("user", text);

if (
typeof window.VibeRun !== "undefined" &&
window.VibeRun &&
typeof window.VibeRun.start === "function"
) {
window.VibeRun.start(text).catch(function () {
callAutotask(text);
});
} else {
callAutotask(text);
}
}

function vibeQuickSubmit(text) {
    if (!text || !text.trim()) return;
    if (
        typeof window.VibeRun !== "undefined" &&
        window.VibeRun &&
        typeof window.VibeRun.start === "function"
    ) {
        window.VibeRun.start(text.trim()).catch(function () {
            callAutotask(text.trim());
        });
    } else {
        callAutotask(text.trim());
    }
}

function setupPipelineTabs() {
}

function setupSidebarCollapse() {
var btn = document.getElementById("agentsSidebarCollapse");
var sidebar = document.getElementById("agentsSidebar");
if (!btn || !sidebar) return;
btn.addEventListener("click", function () {
sidebar.classList.toggle("collapsed");
btn.textContent = sidebar.classList.contains("collapsed")
? "▶"
: "◀";
});
}

function setupWorkspaceAccordions() {
    document.addEventListener("click", function (e) {
        var toggle = e.target.closest(".as-workspace-toggle");
        if (!toggle) return;
        var body = toggle.nextElementSibling;
        var arrow = toggle.querySelector(".as-workspace-arrow");
        if (body) {
            var isOpen = body.style.display !== "none";
            body.style.display = isOpen ? "none" : "";
            if (arrow) arrow.textContent = isOpen ? "▶" : "▼";
        }
    });
}

function setupSidebarActions() {
    var wsBtn = document.getElementById("createWorkspaceBtn");
    if (wsBtn) {
        wsBtn.addEventListener("click", function () {
            if (window.VibeNewProject) window.VibeNewProject.open();
        });
    }
}

function initVibe() {
    setupPipelineTabs();
    setupSidebarCollapse();
    setupWorkspaceAccordions();
    setupSidebarActions();

    var form = document.getElementById("vibeChatForm");
    if (form) form.addEventListener("submit", handleVibeSubmit);  

    if (typeof vibeWireWindowPanels === "function") vibeWireWindowPanels();
    if (window.htmx) {
        document.body.addEventListener("htmx:afterSwap", function () {
            if (typeof vibeWireWindowPanels === "function") vibeWireWindowPanels();
        });
    }

    connectVibeWs();
}

if (document.readyState === "loading") {
(function(){ var __cb = initVibe; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
} else {
initVibe();
}
