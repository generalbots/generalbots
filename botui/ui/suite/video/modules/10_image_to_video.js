"use strict";


(function i2vInit() {
  const grid = document.getElementById("templateGrid");
  const form = document.getElementById("imageToVideoForm");
  const promptField = document.getElementById("i2vPrompt");
  const imageField = document.getElementById("i2vImage");
  const durationField = document.getElementById("i2vDuration");
  const status = document.getElementById("i2vStatus");
  const result = document.getElementById("i2vResult");
  const download = document.getElementById("i2vDownload");
  const refresh = document.getElementById("btnRefreshTemplates");
  const checkStatus = document.getElementById("i2vCheckStatus");
  const newClip = document.getElementById("i2vNewClip");
  const submit = document.getElementById("btnSubmitImageToVideo");
  const historyList = document.getElementById("i2vHistoryList");
  const historyStatus = document.getElementById("i2vHistoryStatus");
  const historySearch = document.getElementById("i2vHistorySearch");
  const historyMore = document.getElementById("i2vHistoryMore");
  const historyRefresh = document.getElementById("i2vHistoryRefresh");
  if (!grid || !form) return;

  let selected = null;
  let job = { id: "", status: "", name: "" };
  let requestPending = false;
  let historyItems = [];
  let historyOffset = 0;
  let historyHasMore = false;
  let historyRequestSeq = 0;
  const jobStorageKey = "gb-video-image-to-video-job";

  const t = (key, fallback) => (window.gbT ? window.gbT(key, fallback) : fallback);

  const say = (message) => {
    if (status) status.textContent = message;
  };

  const updateSubmitState = () => {
    if (submit) submit.disabled = requestPending || !selected;
  };

  const historySay = (message) => { if (historyStatus) historyStatus.textContent = message || ""; };

  const publishReady = (exportId, meta) => {
    if (!exportId || typeof window.dispatchEvent !== "function") return;
    try {
      window.dispatchEvent(new CustomEvent("gb:video-publish-ready", {
        detail: Object.assign({ exportId: String(exportId) }, meta || {})
      }));
    } catch (err) { /* publishing panel is optional */ }
  };

  function clearResult() {
    if (result) result.hidden = true;
    if (download) {
      download.removeAttribute("href");
      delete download.dataset.exportId;
    }
  }

  function renderHistory() {
    if (!historyList) return;
    const query = String((historySearch && historySearch.value) || "").trim().toLowerCase();
    const items = historyItems.filter((item) => {
      const haystack = [item.template_id, item.prompt, item.status, item.created_at].join(" ").toLowerCase();
      return !query || haystack.indexOf(query) !== -1;
    });
    historyList.textContent = "";
    if (!items.length) {
      historyList.textContent = historyItems.length
        ? t("video-image-to-video-history-no-match", "No completed clip matches this search.")
        : t("video-image-to-video-history-empty", "No clips have been generated yet.");
      return;
    }
    items.forEach((item) => {
      const card = document.createElement("article");
      card.className = "image-to-video-history-card";
      const heading = document.createElement("h5");
      heading.textContent = item.template_id || t("video-image-to-video-history-unknown", "Motion clip");
      const meta = document.createElement("p");
      meta.textContent = [item.status, item.created_at, item.duration_ms ? (item.duration_ms / 1000) + "s" : ""].filter(Boolean).join(" · ");
      card.append(heading, meta);
      if (item.prompt) {
        const prompt = document.createElement("p");
        prompt.className = "image-to-video-history-prompt";
        prompt.textContent = item.prompt;
        card.appendChild(prompt);
      }
      if (String(item.status).toLowerCase() === "completed") {
        const actions = document.createElement("div");
        actions.className = "image-to-video-history-actions";
        const preview = document.createElement("video");
        preview.controls = true;
        preview.preload = "metadata";
        preview.src = "/api/video/exports/" + encodeURIComponent(item.export_id) + "/download";
        preview.setAttribute("aria-label", heading.textContent);
        const link = document.createElement("a");
        link.className = "btn btn-sm";
        link.href = preview.src;
        link.download = (item.template_id || "clip") + ".mp4";
        link.textContent = t("video-image-to-video-download", "Download clip");
        const publishBtn = document.createElement("button");
        publishBtn.type = "button";
        publishBtn.className = "btn btn-sm";
        publishBtn.textContent = t("video-publishing-review-clip", "Publish this clip");
        publishBtn.addEventListener("click", () => publishReady(item.export_id, {
          prompt: item.prompt || "", template_id: item.template_id || "", name: heading.textContent
        }));
        actions.append(preview, link, publishBtn);
        card.appendChild(actions);
      } else if (String(item.status).toLowerCase() === "failed") {
        const failed = document.createElement("p");
        failed.textContent = item.error_message || t("video-image-to-video-history-failed", "This clip is unavailable.");
        card.appendChild(failed);
      }
      historyList.appendChild(card);
    });
  }

  async function loadHistory(reset) {
    if (!historyList) return;
    const request = ++historyRequestSeq;
    if (reset) {
      historyOffset = 0;
      historyItems = [];
      historyHasMore = false;
      if (historyMore) historyMore.hidden = true;
    }
    historySay(t("video-image-to-video-history-loading", "Loading recent clips…"));
    try {
      const response = await fetch("/api/video/image-to-video?limit=20&offset=" + historyOffset, { credentials: "include" });
      if (!response.ok) throw new Error(String(response.status));
      const payload = await response.json();
      if (request !== historyRequestSeq) return;
      const items = Array.isArray(payload) ? payload :
        (payload && Array.isArray(payload.items) ? payload.items : []);
      const known = new Set(historyItems.map((item) => String(item.export_id)));
      items.forEach((item) => {
        if (!item || typeof item !== "object" || Array.isArray(item) ||
            typeof item.export_id !== "string" || !item.export_id.trim()) return;
        if (!known.has(item.export_id)) {
          historyItems.push(item);
          known.add(item.export_id);
        }
      });
      historyOffset += items.length;
      historyHasMore = Boolean(payload.has_more);
      if (historyMore) historyMore.hidden = !historyHasMore;
      historySay("");
      renderHistory();
    } catch (err) {
      if (request !== historyRequestSeq) return;
      historySay(t("video-image-to-video-history-error", "Could not load recent clips. Try again."));
    }
  }

  async function loadTemplates() {
    try {
      const response = await fetch("/api/video/motion-templates", {
        credentials: "include",
      });
      if (!response.ok) throw new Error(String(response.status));
      const payload = await response.json();
      const templates = Array.isArray(payload) ? payload : payload.templates || [];
      const available = templates.map((template) => String(template.id || ""));
      const previous = selected;
      if (selected && available.indexOf(String(selected)) === -1) {
        selected = null;
        say(t("video-image-to-video-selection-expired", "The previous template is no longer available. Choose a new template."));
      }
      if (!templates.length) {
        grid.textContent = t(
          "video-image-to-video-no-templates",
          "No motion template is published yet.",
        );
        updateSubmitState();
        return;
      }
      grid.textContent = "";
      templates.forEach((template) => {
        const card = document.createElement("button");
        card.type = "button";
        card.className = "template-card";
        card.dataset.templateId = template.id;
        card.setAttribute("aria-pressed", "false");
        const title = document.createElement("span");
        title.className = "template-card-title";
        title.textContent = template.name || template.id;
        const note = document.createElement("span");
        note.className = "template-card-note";
        note.textContent = template.description || "";
        card.append(title, note);
        card.addEventListener("click", () => {
          selected = template.id;
          grid.querySelectorAll(".template-card").forEach((node) => {
            node.setAttribute("aria-pressed", node === card ? "true" : "false");
          });
          say(t("video-image-to-video-selected", "Selected template: {name}").replace("{name}", title.textContent));
          updateSubmitState();
        });
        if (String(selected || "") === String(template.id || "")) card.setAttribute("aria-pressed", "true");
        grid.append(card);
      });
      updateSubmitState();
    } catch (err) {
      grid.textContent = t("video-image-to-video-templates-error", "Could not load the motion templates.");
    }
  }

  function setBusy(busy) {
    requestPending = busy;
    form.setAttribute("aria-busy", busy ? "true" : "false");
    updateSubmitState();
    if (checkStatus) checkStatus.disabled = busy || !job.id;
  }

  function setJob(exportId, run) {
    const previousId = job.id;
    job = {
      id: String(exportId || ""),
      status: String((run && run.status) || "").toLowerCase(),
      name: (run && run.name) || String(exportId || "")
    };
    if ((previousId && previousId !== job.id) ||
        job.status === "failed" || job.status === "error") {
      clearResult();
    }
    try { sessionStorage.setItem(jobStorageKey, JSON.stringify(job)); } catch (err) { /* optional recovery */ }
    if (checkStatus) checkStatus.disabled = requestPending || !job.id;
  }

  function restoreJob() {
    clearResult();
    try {
      const saved = JSON.parse(sessionStorage.getItem(jobStorageKey) || "null");
      if (saved && saved.id) {
        job = { id: String(saved.id), status: String(saved.status || ""), name: saved.name || String(saved.id) };
        say(t("video-image-to-video-job-restored", "A previous clip is still available. Use Check status to read it."));
      }
    } catch (err) { /* a stale session must not block the form */ }
  }

  async function poll(exportId) {
    if (!exportId || exportId !== job.id) return true;
    const response = await fetch("/api/video/image-to-video/" + encodeURIComponent(exportId), {
      credentials: "include",
    });
    if (!response.ok) throw new Error(String(response.status));
    const run = await response.json();
    const state = String(run.status || "").toLowerCase();
    setJob(exportId, run);
    if (state === "completed" || state === "ready" || state === "succeeded") {
      say(t("video-image-to-video-done", "Clip ready: {name}").replace("{name}", run.name || exportId));
      if (download) {
        download.href = "/api/video/exports/" + encodeURIComponent(exportId) + "/download";
        download.dataset.exportId = exportId;
        if (result) result.hidden = false;
      }
      publishReady(exportId, {
        prompt: run.prompt || "", template_id: run.template_id || "", name: run.name || ""
      });
      return true;
    }
    if (state === "failed" || state === "error") {
      clearResult();
      say(t("video-image-to-video-failed", "The clip could not be generated."));
      return true;
    }
    say(t("video-image-to-video-running", "Generating the clip…"));
    return false;
  }

  async function checkCurrentJob() {
    if (!job.id || requestPending) return;
    setBusy(true);
    try {
      await poll(job.id);
    } catch (err) {
      // A status failure does not invalidate the accepted job. The next click
      // retries this read instead of creating another clip.
      say(t("video-image-to-video-status-error", "Could not check this clip yet. Try again."));
    } finally {
      setBusy(false);
    }
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (requestPending) return;
    if (!selected) {
      say(t("video-image-to-video-need-template", "Pick a motion template first."));
      return;
    }
    const file = imageField && imageField.files ? imageField.files[0] : null;
    if (!file) {
      say(t("video-image-to-video-need-image", "Attach a still image."));
      return;
    }
    setBusy(true);
    clearResult();
    const body = new FormData();
    body.set("template_id", selected);
    body.set("prompt", promptField.value);
    body.set("image", file, file.name);
    if (durationField.value) {
      body.set("duration_ms", String(Number(durationField.value) * 1000));
    }
    say(t("video-image-to-video-running", "Generating the clip…"));
    let accepted = false;
    try {
      const response = await fetch("/api/video/image-to-video", {
        method: "POST",
        credentials: "include",
        body,
      });
      if (!response.ok) throw new Error(String(response.status));
      const submitted = await response.json();
      const exportId = submitted.export_id || (submitted.run && submitted.run.id) || "";
      if (!exportId) throw new Error("missing id");
      accepted = true;
      setJob(exportId, submitted.run || { status: "pending" });
      let done = false;
      for (let attempt = 0; attempt < 40 && !done; attempt += 1) {
        await new Promise((resolve) => setTimeout(resolve, 2500));
        done = await poll(exportId);
      }
      // A render can outlive the polling window. Keep the accepted ID and make
      // the next operation a read of that job, never a second creation POST.
      if (!done) {
        say(t("video-image-to-video-still-running", "The clip is still rendering. Use Check status to read it again."));
      }
    } catch (err) {
      if (accepted) {
        // The creation was accepted; only the status read failed. Keep the job
        // id recoverable so Check status can retry it without another POST.
        say(t("video-image-to-video-status-error", "Could not check this clip yet. Try again."));
      } else {
        clearResult();
        say(t("video-image-to-video-error", "The clip request was refused."));
      }
    } finally {
      setBusy(false);
    }
  });

  if (refresh) refresh.addEventListener("click", loadTemplates);
  if (checkStatus) checkStatus.addEventListener("click", checkCurrentJob);
  if (newClip) newClip.addEventListener("click", () => {
    if (requestPending) return;
    form.reset();
    selected = null;
    job = { id: "", status: "", name: "" };
    try { sessionStorage.removeItem(jobStorageKey); } catch (err) { /* optional recovery */ }
    grid.querySelectorAll(".template-card").forEach((node) => node.setAttribute("aria-pressed", "false"));
    clearResult();
    if (checkStatus) checkStatus.disabled = true;
    say("");
  });
  if (checkStatus) checkStatus.disabled = true;
  updateSubmitState();
  restoreJob();
  if (checkStatus) checkStatus.disabled = !job.id;
  if (historySearch) historySearch.addEventListener("input", renderHistory);
  if (historyMore) historyMore.addEventListener("click", () => loadHistory(false));
  if (historyRefresh) historyRefresh.addEventListener("click", () => loadHistory(true));
  loadHistory(true);
  loadTemplates();
})();
