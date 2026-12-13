/* Issue #3542 — goal planning through the shared Chat handoff.
 *
 * The retired Concierge launcher used to POST a plan and open apps itself.
 * A goal now becomes an ordinary composer draft, reviewed by the person and
 * never sent or executed from here. This file augments `GBEntityChat` so the
 * base handoff stays focused on record references. */
(function (window) {
    "use strict";
    const chat = window.GBEntityChat;
    if (!chat || typeof chat.open !== "function" || typeof chat.attach !== "function") return;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function planGoal(question) {
        const prompt = String(question || "").trim().slice(0, 240) ||
            t("chat-plan-goal-prompt", "Help me break down a goal");
        return chat.open({
            type: "app",
            id: "goal-planning",
            name: t("chat-plan-goal-context", "Goal planning"),
            question: prompt,
            noMention: true
        });
    }

    function attachGoal(host, config) {
        config = config || {};
        return chat.attach(host, {
            id: config.id || "goal-planning",
            entity: {
                type: "app",
                id: "goal-planning",
                name: t("chat-plan-goal-context", "Goal planning")
            },
            context: t("chat-plan-goal-context", "Goal planning"),
            question: config.question || t("chat-plan-goal-prompt", "Help me break down a goal"),
            label: config.label || t("chat-plan-goal-question", "What goal should we break down?"),
            actionLabel: config.actionLabel || t("chat-plan-goal-open", "Plan in Chat"),
            note: config.note || "",
            noMention: true,
            title: config.title || t("chat-plan-goal-title", "Plan a goal"),
            recheck: config.recheck || chat.chatAvailable,
            unavailable: t("chat-plan-goal-unavailable",
                "Goal planning is unavailable in Chat right now. Your draft was kept.")
        });
    }

    chat.planGoal = planGoal;
    chat.attachGoal = attachGoal;
})(window);
