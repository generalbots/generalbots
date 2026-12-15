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
  if (!grid || !form) return;

  let selected = null;
  let job = { id: "", status: "", name: "" };
  let requestPending = false;
  const jobStorageKey = "gb-video-image-to-video-job";

  const t = (key, fallback) => (window.gbT ? window.gbT(key, fallback) : fallback);

  const say = (message) => {
    if (status) status.textContent = message;
  };

  async function loadTemplates() {
    try {
      const response = await fetch("/api/video/motion-templates", {
        credentials: "include",
      });
      if (!response.ok) throw new Error(String(response.status));
      const payload = await response.json();
      const templates = Array.isArray(payload) ? payload : payload.templates || [];
      if (!templates.length) {
        grid.textContent = t(
          "video-image-to-video-no-templates",
          "No motion template is published yet.",
        );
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
        });
        grid.append(card);
      });
    } catch (err) {
      grid.textContent = t("video-image-to-video-templates-error", "Could not load the motion templates.");
    }
  }

  function setBusy(busy) {
    requestPending = busy;
    form.setAttribute("aria-busy", busy ? "true" : "false");
    if (submit) submit.disabled = busy;
    if (checkStatus) checkStatus.disabled = busy || !job.id;
  }

  function setJob(exportId, run) {
    job = {
      id: String(exportId || ""),
      status: String((run && run.status) || "").toLowerCase(),
      name: (run && run.name) || String(exportId || "")
    };
    try { sessionStorage.setItem(jobStorageKey, JSON.stringify(job)); } catch (err) { /* optional recovery */ }
    if (checkStatus) checkStatus.disabled = requestPending || !job.id;
  }

  function restoreJob() {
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
        result.hidden = false;
        download.dataset.exportId = exportId;
      }
      return true;
    }
    if (state === "failed" || state === "error") {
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
    const body = new FormData();
    body.set("template_id", selected);
    body.set("prompt", promptField.value);
    body.set("image", file, file.name);
    if (durationField.value) {
      body.set("duration_ms", String(Number(durationField.value) * 1000));
    }
    say(t("video-image-to-video-running", "Generating the clip…"));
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
      say(t("video-image-to-video-error", "The clip request was refused."));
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
    if (result) result.hidden = true;
    if (download) { download.removeAttribute("href"); delete download.dataset.exportId; }
    if (checkStatus) checkStatus.disabled = true;
    say("");
  });
  if (checkStatus) checkStatus.disabled = true;
  restoreJob();
  if (checkStatus) checkStatus.disabled = !job.id;
  loadTemplates();
})();
