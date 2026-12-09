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
  if (!grid || !form) return;

  let selected = null;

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

  async function poll(exportId) {
    const response = await fetch("/api/video/image-to-video/" + encodeURIComponent(exportId), {
      credentials: "include",
    });
    if (!response.ok) throw new Error(String(response.status));
    const run = await response.json();
    const state = String(run.status || "").toLowerCase();
    if (state === "completed" || state === "ready" || state === "succeeded") {
      say(t("video-image-to-video-done", "Clip ready: {name}").replace("{name}", run.name || exportId));
      if (download) {
        download.href = "/api/video/exports/" + encodeURIComponent(exportId) + "/download";
        result.hidden = false;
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

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!selected) {
      say(t("video-image-to-video-need-template", "Pick a motion template first."));
      return;
    }
    const file = imageField && imageField.files ? imageField.files[0] : null;
    if (!file) {
      say(t("video-image-to-video-need-image", "Attach a still image."));
      return;
    }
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
      form.setAttribute("aria-busy", "true");
      let done = false;
      for (let attempt = 0; attempt < 40 && !done; attempt += 1) {
        await new Promise((resolve) => setTimeout(resolve, 2500));
        done = await poll(exportId);
      }
      // A render can outlive the polling window: say so rather than sit on "Generating…".
      if (!done) {
        say(
          t(
            "video-image-to-video-still-running",
            "The clip is still rendering. Send the request again in a moment to check on it.",
          ),
        );
      }
    } catch (err) {
      say(t("video-image-to-video-error", "The clip request was refused."));
    } finally {
      form.removeAttribute("aria-busy");
    }
  });

  if (refresh) refresh.addEventListener("click", loadTemplates);
  loadTemplates();
})();