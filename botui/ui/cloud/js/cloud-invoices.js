/* Customer invoices belong to the verified branch, never a client-selected tenant. */
(function () {
  "use strict";

  function matches(row, filter) {
    return filter === "all" || row.status === filter ||
      (filter === "open" && ["sent", "unpaid", "partially_paid"].includes(row.status));
  }

  function summary(data, month) {
    if (data.truncated || !data.invoices.length) return null;
    const rows = data.invoices;
    const currency = rows[0].currency;
    if (!/^[A-Z]{3}$/.test(currency) || !rows.every(r => r.currency === currency)) return null;
    // Add decimal strings without rounding individual line items or mixing currencies.
    function sum(items, field) {
      const values = items.map(r => r[field]);
      if (!values.every(v => typeof v === "string" && /^\d+(\.\d+)?$/.test(v))) return "—";
      const scale = Math.max(0, ...values.map(v => (v.split(".")[1] || "").length));
      const units = values.reduce((n, v) => {
        const [whole, fraction = ""] = v.split(".");
        return n + BigInt(whole + fraction.padEnd(scale, "0"));
      }, 0n);
      const digits = units.toString().padStart(scale + 1, "0");
      return currency + " " + (scale ? digits.slice(0, -scale) + "." + digits.slice(-scale) : digits);
    }
    const outstanding = rows.filter(r => matches(r, "open") || matches(r, "overdue"));
    return {
      due: sum(outstanding, "amount_due"),
      paid: sum(rows.filter(r => r.status === "paid" && r.paid_at?.slice(0, 7) === month), "amount_paid"),
      open: String(outstanding.length)
    };
  }

  function verifiedRows(data) {
    return data?.branch_scoped === true && Array.isArray(data.invoices) &&
      data.invoices.every(row => row && typeof row.number === "string" &&
        typeof row.total === "string" && typeof row.status === "string" &&
        typeof row.currency === "string");
  }

  if (typeof module !== "undefined") {
    module.exports = { matches, summary, verifiedRows };
    return;
  }
  const body = document.getElementById("invoices-body");
  const filters = document.querySelectorAll("[data-invoice-filter]");
  let filter = "all";
  let data = null;
  let pending;

  function message(key, fallback, retry) {
    body.replaceChildren();
    const cell = body.insertRow().insertCell();
    cell.colSpan = 5;
    cell.textContent = gbT(key, fallback);
    if (retry) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "cat-pill";
      button.textContent = gbT("cloud-retry-load", "Retry");
      button.addEventListener("click", load);
      cell.append(" ", button);
    }
  }

  function render() {
    if (!data) return;
    body.replaceChildren();
    const labels = { paid: "cloud-invoices-filter-paid", overdue: "cloud-invoices-filter-overdue", open: "cloud-invoices-open" };
    for (const item of data.invoices.filter(row => matches(row, filter))) {
      const tr = body.insertRow();
      const label = Object.hasOwn(labels, item.status) ? gbT(labels[item.status], item.status) : item.status;
      for (const value of [item.number, item.issue_date, item.customer, item.currency + " " + item.total, label]) {
        tr.insertCell().textContent = value || "—";
      }
    }
    if (!body.rows.length) message("cloud-invoices-empty", "No invoices yet.");
  }

  async function load() {
    pending?.abort();
    const request = new AbortController();
    pending = request;
    data = null;
    const stats = document.querySelector(".stats-row");
    stats.style.display = "none";
    for (const node of stats.querySelectorAll(".stat-value")) node.textContent = "—";
    message("cloud-loading", "Loading...");
    const timeout = setTimeout(() => request.abort(), 15000);
    try {
      const context = window.GBCloudShell?.getContext?.();
      if (context && (context.workspace !== "default" || context.provider !== "generalbots")) {
        throw new Error("Unsupported invoice scope");
      }
      const token = typeof getToken === "function" ? getToken() : null;
      const response = await fetch("/api/cloud/invoices", {
        headers: token ? { Authorization: "Bearer " + token } : {},
        credentials: "same-origin", cache: "no-store", signal: request.signal
      });
      if (!response.ok) throw new Error("Invoice request failed");
      const result = await response.json();
      if (request !== pending) return;
      if (!verifiedRows(result)) throw new Error("Missing invoice scope");
      const totals = summary(result, new Date().toISOString().slice(0, 7));
      if (totals) {
        for (const key of Object.keys(totals)) document.getElementById("inv-" + key).textContent = totals[key];
        stats.style.removeProperty("display");
      }
      data = result;
      render();
    } catch (_) {
      if (request === pending) message("cloud-invoices-load-failed", "Failed to load invoices", true);
    } finally {
      clearTimeout(timeout);
    }
  }

  for (const button of filters) button.addEventListener("click", () => {
    filter = button.dataset.invoiceFilter;
    for (const other of filters) {
      other.classList.toggle("active", other === button);
      other.setAttribute("aria-pressed", String(other === button));
    }
    render();
  });
  window.addEventListener("gb:cloud-context-change", load);
  document.addEventListener("DOMContentLoaded", load);
})();
