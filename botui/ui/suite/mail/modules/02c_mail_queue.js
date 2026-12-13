"use strict";

  // ---- Outbox: messages still waiting to be sent (#3298) -------------------
  // The composer answered "Email sent" while the spool entry waited invisibly.
  // This strip reads `GET /api/email/queue` and shows, per message, how long it
  // has been waiting and when the next retry is due. Every number comes from the
  // entry (`created_epoch`, `next_attempt_epoch`, `attempts`), only formatted.
  var MAIL_QUEUE_ROUTE = "/api/email/queue";
  var MAIL_QUEUE_POLL_MS = 60000;
  var mailQueue = { payload: null, timer: null };
  function mailQueueDuration(seconds) {
    var value = Math.max(0, Math.round(Number(seconds) || 0));
    if (value < 60) return mailT("mail-queue-duration-seconds", "{ $count } s", { count: value });
    if (value < 3600) return mailT("mail-queue-duration-minutes", "{ $count } min", { count: Math.floor(value / 60) });
    if (value < 86400) return mailT("mail-queue-duration-hours", "{ $count } h", { count: Math.floor(value / 3600) });
    return mailT("mail-queue-duration-days", "{ $count } d", { count: Math.floor(value / 86400) });
  }
  function mailQueueAttempts(attempts) {
    var count = Math.max(0, Math.round(Number(attempts) || 0));
    if (count === 0) return mailT("mail-queue-attempts-none", "not tried yet");
    if (count === 1) return mailT("mail-queue-attempts-one", "1 failed attempt");
    return mailT("mail-queue-attempts-many", "{ $count } failed attempts", { count: count });
  }
  // Pure: the lines of one spool entry, from the entry's own numbers.
  function mailQueueLines(entry, nowEpoch, flaggedDead) {
    var record = entry || {};
    var attempts = mailQueueAttempts(record.attempts);
    if (flaggedDead === true || record.dead === true) {
      return { line: mailT("mail-queue-dead", "not sent — see the log"), attempts: attempts, dead: true };
    }
    var age = Math.max(0, nowEpoch - (Number(record.created_epoch) || 0));
    var wait = (Number(record.next_attempt_epoch) || 0) - nowEpoch;
    var line = wait > 0
      ? mailT("mail-queue-waiting", "queued { $age } · retry in { $wait }", {
        age: mailQueueDuration(age), wait: mailQueueDuration(wait) })
      : mailT("mail-queue-waiting-due", "queued { $age } · retry now", { age: mailQueueDuration(age) });
    return { line: line, attempts: attempts, dead: false };
  }
  // The strip sits above the mailbox panes; a replaced fragment gets a new one,
  // so a swap never leaves two of them behind.
  function mailQueueStrip() {
    var host = document.querySelector(".mail-main") || document.querySelector(".mail-layout");
    if (!host) return null;
    var strip = document.getElementById("mail-queue-status");
    if (strip && strip.parentNode === host) return strip;
    if (strip && strip.parentNode) strip.parentNode.removeChild(strip);
    strip = document.createElement("section");
    strip.id = "mail-queue-status";
    strip.className = "mail-queue-status";
    strip.hidden = true;
    var title = document.createElement("h2");
    title.className = "mail-queue-title";
    title.textContent = mailT("mail-queue-title", "Outbox — waiting to be sent");
    strip.setAttribute("aria-label", title.textContent);
    var items = document.createElement("ul");
    items.className = "mail-queue-items";
    var dead = document.createElement("p");
    dead.className = "mail-queue-dead";
    dead.setAttribute("role", "status");
    dead.setAttribute("aria-live", "polite");
    [title, items, dead].forEach(function (node) { strip.appendChild(node); });
    host.insertBefore(strip, host.firstChild);
    return strip;
  }
  function mailQueueRow(entry, nowEpoch, dead) {
    var record = entry || {};
    var lines = mailQueueLines(record, nowEpoch, dead);
    var row = document.createElement("li");
    row.className = "mail-queue-item";
    row.dataset.messageId = String(record.message_id || "");
    row.dataset.attempts = String(Math.max(0, Math.round(Number(record.attempts) || 0)));
    row.dataset.dead = lines.dead ? "1" : "0";
    var recipients = Array.isArray(record.recipients) ? record.recipients : [];
    if (recipients.length) {
      var to = document.createElement("span");
      to.className = "mail-queue-recipients";
      to.textContent = mailT("mail-queue-to", "to { $recipients }", { recipients: recipients.join(", ") });
      row.appendChild(to);
    }
    var line = document.createElement("span");
    line.className = "mail-queue-line";
    line.textContent = lines.line;
    var tries = document.createElement("span");
    tries.className = "mail-queue-attempts";
    tries.textContent = lines.attempts;
    row.appendChild(line);
    row.appendChild(tries);
    return row;
  }
  function mailQueueRender() {
    var strip = mailQueueStrip();
    if (!strip) return;
    var items = strip.querySelector(".mail-queue-items");
    var deadLine = strip.querySelector(".mail-queue-dead");
    if (!items || !deadLine) return;
    var payload = mailQueue.payload || {};
    var queued = Array.isArray(payload.queued) ? payload.queued : [];
    var dead = Array.isArray(payload.dead) ? payload.dead : [];
    var now = Number(payload.now) || 0;
    while (items.firstChild) items.removeChild(items.firstChild);
    queued.forEach(function (entry) { items.appendChild(mailQueueRow(entry, now, false)); });
    dead.forEach(function (entry) { items.appendChild(mailQueueRow(entry, now, true)); });
    deadLine.textContent = dead.length === 0 ? "" : dead.length === 1
      ? mailT("mail-queue-dead", "not sent — see the log")
      : mailT("mail-queue-dead-count", "{ $count } messages were not sent — see the log", { count: dead.length });
    deadLine.hidden = dead.length === 0;
    strip.hidden = queued.length === 0 && dead.length === 0;
  }
  function mailQueueRefresh() {
    var token = mailSuiteToken();
    if (!token && !mailHasSession()) return Promise.resolve(null);
    var options = { headers: mailAuthHeaders(token), credentials: "same-origin" };
    var request = (window.GBSession && typeof window.GBSession.fetch === "function")
      ? window.GBSession.fetch(MAIL_QUEUE_ROUTE, options)
      : fetch(MAIL_QUEUE_ROUTE, options);
    return request
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (result) {
        var data = result && result.data !== undefined ? result.data : result;
        mailQueue.payload = data && typeof data === "object" ? data : null;
        mailQueueRender();
        return mailQueue.payload;
      })
      .catch(function (error) {
        console.debug("[gb-mail] outbound queue unavailable:", error);
        return null;
      });
  }
  function mailQueueStop() {
    if (mailQueue.timer) clearInterval(mailQueue.timer);
    mailQueue.timer = null;
  }
  function mailQueueStart() {
    mailQueueStop();
    // One read a minute, the drain's own cadence: the countdown on screen never
    // runs ahead of the spool it describes.
    mailQueue.timer = setInterval(mailQueueRefresh, MAIL_QUEUE_POLL_MS);
    // Node (the offline harness) would otherwise wait for a browser timer.
    if (mailQueue.timer && typeof mailQueue.timer.unref === "function") mailQueue.timer.unref();
  }
  window.GBMailQueue = {
    route: MAIL_QUEUE_ROUTE, lines: mailQueueLines, duration: mailQueueDuration,
    attempts: mailQueueAttempts, strip: mailQueueStrip, render: mailQueueRender,
    refresh: mailQueueRefresh, start: mailQueueStart, stop: mailQueueStop,
  };
  if (!window.__mailQueueBound) {
    window.__mailQueueBound = true;
    document.addEventListener("localeChanged", function () { mailQueueRender(); });
    document.addEventListener("htmx:afterSwap", function () { mailQueueRender(); });
  }
  mailQueueRefresh();
  mailQueueStart();
