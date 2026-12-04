

if (typeof TasksIntentSecurity === "undefined") {
  var TasksIntentSecurity = {
    escapeHtml: function (value) {
      if (value === null || value === undefined) return "";
      return String(value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#39;");
    },

    safeHttpUrl: function (value) {
      if (value === null || value === undefined) return null;
      const raw = String(value).trim();
      if (!raw) return null;
      let parsed;
      try {
        const base =
          typeof window !== "undefined" &&
          window.location &&
          window.location.href
            ? window.location.href
            : undefined;
        parsed = base ? new URL(raw, base) : new URL(raw);
      } catch (e) {
        return null;
      }
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        return null;
      }
      return parsed.href;
    },

    t: function (key, fallback) {
      return typeof window !== "undefined" && window.gbT
        ? window.gbT(key, fallback)
        : fallback;
    },

    renderResult: function (resultDiv, response) {
      if (!resultDiv) return;
      const S = TasksIntentSecurity;
      const card = document.createElement("div");
      card.className = "result-card";
      const message = document.createElement("div");

      if (response && response.success) {
        message.className = "result-message result-success";
        message.innerHTML =
          "✓ " +
          S.escapeHtml(
            response.message || S.t("tasks-intent-done", "Done!"),
          );
        card.appendChild(message);

        if (response.app_url) {
          const safeUrl = S.safeHttpUrl(response.app_url);
          if (safeUrl) {
            const link = document.createElement("a");
            link.className = "result-link";
            link.setAttribute("href", safeUrl);
            link.setAttribute("target", "_blank");
            link.setAttribute("rel", "noopener noreferrer");
            link.textContent = S.t("tasks-intent-open-app", "Open App →");
            card.appendChild(link);
          }
        }

        if (response.task_id) {
          const meta = document.createElement("div");
          meta.setAttribute(
            "style",
            "margin-top:8px;color:#666;font-size: var(--id-text-xs);",
          );
          meta.innerHTML =
            S.t("tasks-intent-task-id", "Task ID:") +
            " " +
            S.escapeHtml(response.task_id);
          card.appendChild(meta);
        }
      } else {
        message.className = "result-message result-error";
        message.innerHTML =
          "✗ " +
          S.escapeHtml(
            (response && (response.error || response.message)) ||
              S.t("tasks-intent-error", "Something went wrong"),
          );
        card.appendChild(message);
      }

      resultDiv.innerHTML = "";
      resultDiv.appendChild(card);
    },

    selfTest: function () {
      const S = TasksIntentSecurity;
      const results = [];
      const check = function (name, pass, detail) {
        results.push({ name: name, pass: !!pass, detail: detail || "" });
      };

      const payload = '<img src=x onerror="window.__gbXssFired=true">';
      const escaped = S.escapeHtml(payload);
      check(
        "escapeHtml strips markup",
        escaped.indexOf("<") === -1 && escaped.indexOf(">") === -1,
        escaped,
      );
      check("escapeHtml strips quotes", escaped.indexOf('"') === -1, escaped);
      check("reject javascript:", S.safeHttpUrl("javascript:alert(1)") === null);
      check(
        "reject obfuscated javascript:",
        S.safeHttpUrl("java\tscript:alert(1)") === null,
      );
      check(
        "reject data:",
        S.safeHttpUrl("data:text/html,<script>alert(1)</script>") === null,
      );
      check("allow https", !!S.safeHttpUrl("https://example.com/app"));
      const attr = S.safeHttpUrl(
        'https://example.com/app?a=1" onmouseover="alert(1)',
      );
      check("attr payload encoded", !!attr && attr.indexOf('"') === -1, attr);

      if (typeof document !== "undefined") {
        const host = document.createElement("div");
        S.renderResult(host, {
          success: true,
          message: payload,
          app_url: 'javascript:alert(1)" onmouseover="alert(1)',
          task_id: payload,
        });
        check("no img element rendered", host.querySelector("img") === null);
        const anchor = host.querySelector("a");
        check(
          "no javascript href rendered",
          !anchor || anchor.getAttribute("href").indexOf("javascript:") !== 0,
          anchor ? anchor.getAttribute("href") : "no link",
        );
      }
      return results;
    },
  };
}
