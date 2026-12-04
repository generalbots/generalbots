function callAutotask(intent) {
    vibeAddMsg("system", "🔌 AgentLoop unavailable — could not start a Vibe run.");
    vibeAddMsg(
        "bot",
        "I could not reach the agent backend for: **" + esc(intent) + "**.\n\n" +
            "This request was not executed. Please retry — if the problem persists, " +
            "the Vibe run service is down and needs a restart.",
    );
}
