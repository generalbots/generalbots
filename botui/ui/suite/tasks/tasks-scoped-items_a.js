
function updateItemsInPlace(container, items) {
  if (!container || !items) return;

  for (const item of items) {
    const itemId = item.id || item.name || item.display_name;
    const itemName = item.name || item.display_name;
    let itemEl = container.querySelector(`[data-item-id="${itemId}"]`);

    // If item not found by ID, try to find by name (backend may regenerate IDs)
    if (!itemEl && itemName) {
      const allItems = container.querySelectorAll(".tree-item");
      for (const el of allItems) {
        const nameEl = el.querySelector(".tree-item-name");
        if (nameEl && nameEl.textContent === itemName) {
          itemEl = el;
          // Update the data-item-id to the new ID for future lookups
          itemEl.setAttribute("data-item-id", itemId);
          break;
        }
      }
    }

    if (!itemEl) {
      // New item - append it
      container.insertAdjacentHTML("beforeend", buildItemHTML(item));
      continue;
    }

    const rawStatus = item.status || "Pending";
    const status = rawStatus.toLowerCase();

    // Update item class
    const newClasses = `tree-item ${status}`;
    if (itemEl.className !== newClasses) {
      itemEl.className = newClasses;
    }

    // Update dot
    const dot = itemEl.querySelector(".tree-item-dot");
    if (dot) {
      const dotClasses = `tree-item-dot ${status}`;
      if (dot.className !== dotClasses) {
        dot.className = dotClasses;
      }
    }

    // Update check
    const check = itemEl.querySelector(".tree-item-check");
    if (check) {
      const checkClasses = `tree-item-check ${status}`;
      if (check.className !== checkClasses) {
        check.className = checkClasses;
      }
      const checkText = status === "completed" && window.GBIcons
        ? window.GBIcons.html("check", 13) : "";
      if (check.textContent !== checkText) {
        check.textContent = checkText;
      }
    }

    // Update duration
    const durationEl = itemEl.querySelector(".tree-item-duration");
    if (durationEl && item.duration_seconds) {
      const durationText =
        item.duration_seconds >= 60
          ? `Duration: ${Math.floor(item.duration_seconds / 60)} min`
          : `Duration: ${item.duration_seconds} sec`;
      if (durationEl.textContent !== durationText) {
        durationEl.textContent = durationText;
      }
    }
  }
}

function updateTerminalStats(taskId, manifest) {
  const processedEl = document.getElementById(`terminal-processed-${taskId}`);
  if (processedEl && manifest.terminal?.stats?.processed) {
    processedEl.textContent = manifest.terminal.stats.processed;
  }

  const etaEl = document.getElementById(`terminal-eta-${taskId}`);
  if (etaEl && manifest.terminal?.stats?.eta) {
    etaEl.textContent = manifest.terminal.stats.eta;
  }
}

function escapeHtml(value) {
  if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
  return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function updateActivityMetrics(activity) {
  if (!activity) return;

  const metricsEl = document.getElementById("floating-activity-metrics");
  if (!metricsEl) return;

  let html = "";

  if (activity.phase) {
    html += `<div class="metric-row"><span class="metric-label">Phase:</span> <span class="metric-value phase-${activity.phase}">${activity.phase.toUpperCase()}</span></div>`;
  }

  if (activity.items_processed !== undefined) {
    const total = activity.items_total ? `/${activity.items_total}` : "";
    html += `<div class="metric-row"><span class="metric-label">Processed:</span> <span class="metric-value">${activity.items_processed}${total} items</span></div>`;
  }

  if (activity.speed_per_min) {
    html += `<div class="metric-row"><span class="metric-label">Speed:</span> <span class="metric-value">~${activity.speed_per_min.toFixed(1)} items/min</span></div>`;
  }

  if (activity.eta_seconds) {
    const mins = Math.floor(activity.eta_seconds / 60);
    const secs = activity.eta_seconds % 60;
    const eta = mins > 0 ? `${mins}m ${secs}s` : `${secs}s`;
    html += `<div class="metric-row"><span class="metric-label">ETA:</span> <span class="metric-value">${eta}</span></div>`;
  }

  if (activity.bytes_processed) {
    const kb = (activity.bytes_processed / 1024).toFixed(1);
    html += `<div class="metric-row"><span class="metric-label">Generated:</span> <span class="metric-value">${kb} KB</span></div>`;
  }

  if (activity.tokens_used) {
    const tokenText = (window.i18n && typeof window.i18n.formatNumber === "function")
      ? window.i18n.formatNumber(Number(activity.tokens_used))
      : gbFormatNumber(Number(activity.tokens_used), {}, (window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale()) || undefined);
    html += `<div class="metric-row"><span class="metric-label">Tokens:</span> <span class="metric-value">${tokenText}</span></div>`;
  }

  if (activity.files_created && activity.files_created.length > 0) {
    html += `<div class="metric-row"><span class="metric-label">Files:</span> <span class="metric-value">${activity.files_created.length} created</span></div>`;
  }

  if (activity.tables_created && activity.tables_created.length > 0) {
    html += `<div class="metric-row"><span class="metric-label">Tables:</span> <span class="metric-value">${activity.tables_created.length} synced</span></div>`;
  }

  if (activity.current_item) {
    html += `<div class="metric-row current-item"><span class="metric-label">Current:</span> <span class="metric-value">${activity.current_item}</span></div>`;
  }

  metricsEl.innerHTML = html;
}

function logFinalStats(activity) {
  if (!activity) return;

  addAgentLog("info", "─────────────────────────────────");
  addAgentLog("info", "GENERATION COMPLETE");

  if (activity.files_created && activity.files_created.length > 0) {
    addAgentLog("success", `Files created: ${activity.files_created.length}`);
    activity.files_created.forEach((f) => addAgentLog("info", `  • ${f}`));
  }

  if (activity.tables_created && activity.tables_created.length > 0) {
    addAgentLog("success", `Tables synced: ${activity.tables_created.length}`);
    activity.tables_created.forEach((t) => addAgentLog("info", `  • ${t}`));
  }

  if (activity.bytes_processed) {
    const kb = (activity.bytes_processed / 1024).toFixed(1);
    addAgentLog("info", `Total size: ${kb} KB`);
  }

  addAgentLog("info", "─────────────────────────────────");
}

// =============================================================================
// FLOATING PROGRESS PANEL
// =============================================================================

// Update terminal in the detail panel with real-time data
function updateDetailTerminal(taskId, message, step, activity) {
  // Try multiple selectors to find the terminal
  let terminalOutput = document.getElementById(`terminal-output-${taskId}`);

  if (!terminalOutput) {
    // Try the currently visible terminal output (any task)
    terminalOutput = document.getElementById("window-tasks").querySelector(".taskmd-terminal-output");
  }

  if (!terminalOutput) {
    // Try generic terminal output
    terminalOutput = document.getElementById("window-tasks").querySelector(".terminal-output-rich");
  }

  if (!terminalOutput) {
    gbLog.debug("[Terminal] No terminal element found for task:", taskId);
    return;
  }

  // Ensure message is a string
  const messageStr =
    typeof message === "string" ? message : JSON.stringify(message) || "";
  gbLog.debug(
    "[Terminal] Adding line to terminal:",
    messageStr.substring(0, 50),
  );
  addTerminalLine(terminalOutput, messageStr, step, activity);
}

// #2839 — untrusted LLM/status text is rendered with innerHTML by
// tasks-scoped-items_b.js. Every markdown helper must escape before it adds
// any markup of its own, otherwise raw <img onerror>/<svg onload> survive.
function escapeMarkdownText(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

// escapeMarkdownText() intentionally leaves quotes alone (they are harmless in
// text nodes), but a bare `"`/`'` breaks out of href="...". Escape them only
// where a value is interpolated into an attribute.
function escapeHtmlAttributeValue(value) {
  return String(value == null ? "" : value)
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

// Only http(s) and relative/fragment URLs are safe for an anchor. Control
// characters and whitespace are stripped first because browsers ignore them
// inside a scheme (java\tscript: still executes).
function safeLinkHref(value) {
  const href = String(value == null ? "" : value)
    .replace(/[\u0000-\u0020\u00A0]/g, "")
    .trim();
  if (!href) return "#";
  // No scheme => relative path, fragment or protocol-relative URL: safe.
  if (!/^[a-z][a-z0-9+.-]*:/i.test(href)) return href;
  // Explicit scheme => allow http/https only; neutralise everything else.
  return /^https?:\/\//i.test(href) ? href : "#";
}

// Simple markdown parser for terminal/LLM output
function parseMarkdown(text) {
  if (!text) return "";

  let html = text;

  // Escape HTML first (untrusted LLM output).
  html = escapeMarkdownText(html);

  // Code blocks (```language\ncode```) - must be before other replacements
  html = html.replace(/```(\w*)\n?([\s\S]*?)```/g, (match, lang, code) => {
    const langClass = lang ? ` data-lang="${lang}"` : "";
    return `<pre class="terminal-code"${langClass}><code>${code.trim()}</code></pre>`;
  }, 100);

  // Headers (# ## ###)
  html = html.replace(/^### (.+)$/gm, '<h3 class="terminal-h3">$1</h3>');
  html = html.replace(/^## (.+)$/gm, '<h2 class="terminal-h2">$1</h2>');
  html = html.replace(/^# (.+)$/gm, '<h1 class="terminal-h1">$1</h1>');

  // Bold (**text** or __text__)
  html = html.replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>");
  html = html.replace(/__(.+?)__/g, "<strong>$1</strong>");

  // Italic (*text* or _text_)
  html = html.replace(/\*([^*]+)\*/g, "<em>$1</em>");
  html = html.replace(/_([^_]+)_/g, "<em>$1</em>");

  // Inline code (`code`)
  html = html.replace(
    /`([^`]+)`/g,
    '<code class="terminal-inline-code">$1</code>',
  );

  // Links [text](url) — #2839: validate the scheme and escape quotes so the
  // URL can never break out of href="..." (e.g. [x](" onmouseover="alert(1)).
  html = html.replace(
    /\[([^\]]+)\]\(([^)]+)\)/g,
    function () {
      const label = arguments[1];
      const url = arguments[2];
      const href = escapeHtmlAttributeValue(safeLinkHref(url));
      const text = escapeHtmlAttributeValue(label);
      return `<a href="${href}" target="_blank" rel="noopener noreferrer">${text}</a>`;
    },
  );

  // Unordered lists (- item or * item)
  html = html.replace(/^[-*]\s+(.+)$/gm, '<li class="terminal-li">$1</li>');
  // Wrap consecutive li elements in ul
  html = html.replace(
    /(<li class="terminal-li">.*<\/li>\n?)+/g,
    (match) => `<ul class="terminal-ul">${match}</ul>`,
  );

  // Ordered lists (1. item)
  html = html.replace(/^\d+\.\s+(.+)$/gm, '<li class="terminal-oli">$1</li>');
  html = html.replace(
    /(<li class="terminal-oli">.*<\/li>\n?)+/g,
    (match) => `<ol class="terminal-ol">${match}</ol>`,
  );

  // Blockquotes (> text)
  html = html.replace(
    /^>\s+(.+)$/gm,
    '<blockquote class="terminal-quote">$1</blockquote>',
  );

  // Horizontal rule (--- or ***)
  html = html.replace(/^[-*]{3,}$/gm, '<hr class="terminal-hr">');

  // Checkmarks
  html = html.replace(/^✓\s*/gm, '<span class="check-mark">' + (window.GBIcons ? window.GBIcons.html("check", 14) : "") + '</span> ');
  html = html.replace(/^\[x\]/gim, '<span class="check-mark">' + (window.GBIcons ? window.GBIcons.html("check", 14) : "") + '</span>');
  html = html.replace(/^\[ \]/g, '<span class="check-empty">' + (window.GBIcons ? window.GBIcons.html("circle", 14) : "") + '</span>');

  // Line breaks - convert double newlines to paragraphs
  html = html.replace(/\n\n+/g, '</p><p class="terminal-p">');
  if (!html.startsWith("<")) {
    html = '<p class="terminal-p">' + html + "</p>";
  }

  return html;
}

// Format markdown-like text for terminal display (simple version for status messages)
function formatTerminalMarkdown(text) {
  if (!text) return "";

  // #2839 — this is the missing escape pass. Without it <img onerror> and
  // <svg onload> reached line.innerHTML unchanged in addTerminalLine().
  text = escapeMarkdownText(text);

  // Headers (## Header)
  text = text.replace(
    /^##\s+(.+)$/gm,
    '<strong class="terminal-header">$1</strong>',
  );

  // Bold (**text**)
  text = text.replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>");

  // Inline code (`code`)
  text = text.replace(/`([^`]+)`/g, "<code>$1</code>");

  // Code blocks (```code```)
  text = text.replace(
    /```([\s\S]*?)```/g,
    '<pre class="terminal-code"><code>$1</code></pre>',
  );

  // List items (- item)
  text = text.replace(/^-\s+(.+)$/gm, "  • $1");

  // Checkmarks
  text = text.replace(/^✓\s*/gm, '<span class="check-mark">' + (window.GBIcons ? window.GBIcons.html("check", 14) : "") + '</span> ');

  return text;
}

// Render full markdown content (for LLM output)
