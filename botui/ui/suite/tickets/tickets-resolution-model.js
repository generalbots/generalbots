"use strict";

(function (window) {
    if (window.GBTicketResolutionModel) return;

    const STEP_LIMIT = 30;
    const outcomes = ["pending", "tried", "worked", "failed", "skipped"];

    function id() {
        const bytes = window.crypto.getRandomValues(new Uint8Array(16));
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        const hex = Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
        return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join("-");
    }

    function newStep(text = "") {
        return { id: id(), text, outcome: "pending", reason: "", evidence: "" };
    }

    function newWorksheet() {
        return { id: id(), source: null, steps: [], summary: "", customerConfirmed: false, publicDraft: "" };
    }

    function articleSteps(article) {
        const lines = article.body.split(/\r?\n/);
        const list = /^(?:\d+[.)]|[-*+])\s+(?:\[[ xX]\]\s+)?/;
        const steps = [];
        let previous = null;
        for (const line of lines) {
            const trimmed = line.trim();
            if (list.test(trimmed)) {
                previous = steps.length;
                steps.push(trimmed.replace(list, ""));
            } else if (previous !== null && trimmed && /^\s/.test(line)) {
                steps[previous] += "\n" + trimmed;
            } else if (trimmed) {
                previous = null;
            }
        }
        const text = steps.length ? steps : lines.map(line => line.trim()).filter(Boolean);
        if (!text.length || text.length > STEP_LIMIT || text.some(line => line.length > 1000)) return null;
        return text.map(newStep);
    }

    function unresolved(steps) {
        return steps.filter(step => step.outcome !== "worked" && step.outcome !== "skipped");
    }

    function payload(worksheet, action, status) {
        const { source, steps, summary, customerConfirmed } = worksheet;
        if ((!summary.trim() && !steps.length) || steps.some(step => {
            const needsReason = ["tried", "failed", "skipped"].includes(step.outcome);
            const evidence = step.evidence.trim();
            return !step.text.trim() || (needsReason && !step.reason.trim())
                || (evidence && !/^https?:\/\/[^\s]+$/.test(evidence));
        })) return null;
        return {
            id: worksheet.id,
            worksheet: {
                source: source ? { id: source.id, revision: source.revision } : null,
                steps: steps.map(step => ({ ...step, evidence: step.evidence.trim() })),
                summary: summary.trim(), customer_confirmed: customerConfirmed,
                action, expected_status: status,
            },
        };
    }

    function selectedReply(textarea) {
        return textarea.value.slice(textarea.selectionStart, textarea.selectionEnd).trim();
    }

    window.GBTicketResolutionModel = { STEP_LIMIT, outcomes, newStep, newWorksheet, articleSteps, unresolved, payload, selectedReply };
})(window);
