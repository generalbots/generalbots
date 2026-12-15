"""Capture matrix and selectors for the production shells under test."""

CHROME = "131.0.6778.33"
EPOCH = 1734350400000
LOCALES = ("en", "pt-BR")
VIEWPORTS = ((360, 800), (768, 936), (1363, 936), (1440, 900))
ASSISTANT = "/suite/assistant/assistant.html"
DESKTOP = "/suite/desktop.html"
EPIC_IDS = frozenset("""
settings about vibe xrm campaigns events approvals analytics attendant lists tasks
automations chat terminal preview memory drive editor designer browser canvas database
desktop player mail meet docs slides paper plan goals project calendar billing products
research people tickets social tax video jukebox vision fraud integrations vault plugins
hr banking pos retail handoff kyc clock timeclock o365 learn minutes sheet calculator
notepad store notes translation migration photos timer weather recycle workspace monitoring
""".split())

RAIL = {
    "rail": "#gb-sidebar", "switch": ".gb-app-switch",
    "rail-toggle": "#gbSidebarToggle", "new-chat": "#gbNewChat",
    "rail-heading": ".gb-rail-chat .gb-strip", "appearance": "#gbNavAppearance",
}
ASSISTANT_STATES = {
    "rest": {
        "frame": "#gb-main", "command-group": ".gb-composer-row",
        "input": "#gbInputDock", "send": "#gbSendDock",
        "breadcrumb": ".gb-breadcrumb", "footer": ".gb-shell-status",
    },
    "rail": RAIL,
    "selected": {"selected-row": "#gbConversations .gb-conv-item.active"},
    "focus": {"toggle-focus": "#gbSidebarToggle:focus-visible"},
    "hover": {"appearance-hover": "#gbNavAppearance:hover"},
    "pressed": {"toggle-pressed": "#gbSidebarToggle:active"},
    "disabled": {"send-disabled": "#gbSendDock:disabled"},
    "dialog": {"dialog": "#gbAppearanceDialog[open]"},
}
DESKTOP_STATES = {
    "window": {},
    "cascade": {},
    "chat-before": {"toolbar": "#chatHeaderActions:not(:has(.gb-parity-workshop-btn))"},
    "chat-after": {"toolbar": "#chatHeaderActions:has(.gb-parity-workshop-btn)"},
    "menu": {"menu": '.toolbar-overflow-menu[role="menu"]:not([hidden])'},
    "floating": {},
}
NEGATIVE = {
    "shift": ("#gb-main", "transform", "translateX(1px)"),
    "stroke": ("#gbSendDock svg", "stroke-width", "5px"),
    "clipping": ("#gbNewChat > span", "max-width", "8px"),
    "scheme": ("html", "data-color-scheme", "light"),
}


def case(app, state, width, height, locale, scheme, os_scheme, zoom):
    return f"{app}.{state}.{width}x{height}.{locale}.{scheme}-{os_scheme}.{zoom}"


def required(ids):
    result = set()
    for width, height in VIEWPORTS:
        for scheme, os_scheme in (("system", "light"), ("dark", "light"), ("light", "dark"),
                                  ("system", "dark")):
            result.add(case("assistant", "rest", width, height, "en", scheme, os_scheme, 100))
    for state in ASSISTANT_STATES.keys() - {"rest"}:
        for scheme in ("light", "dark"):
            result.add(case("assistant", state, 1363, 936, "en", scheme, "light", 100))
    for app in ids:
        result.add(case(app, "window", 1363, 936, "en", "system", "light", 100))
    for app in ("xrm", "mail", "docs"):
        for width, height in ((1280, 720), (1363, 936), (1440, 900)):
            result.add(case(app, "cascade", width, height, "en", "system", "light", 100))
    for app in ("xrm", "tasks", "drive", "billing"):
        result.add(case(app, "floating", 1440, 900, "en", "system", "light", 100))
    for app in ("docs", "slides", "sheet"):
        result.add(case(app, "menu", 768, 936, "pt-BR", "dark", "light", 200))
    for width, height in VIEWPORTS[:3]:
        for locale in LOCALES:
            for zoom in (100, 200):
                for scheme in ("light", "dark"):
                    for state in ("chat-before", "chat-after"):
                        result.add(case("chat", state, width, height, locale, scheme, "light", zoom))
    return result
