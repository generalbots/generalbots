"use strict";

/* #3536 — Continue learning, enrollment state and the retryable enroll flow.
 * Kept out of learn-app.js so the console file stays under the 450-line limit. */
(function (window) {
  if (window.GBLearnEnroll) return;

  var api = null;
  var selected = null;
  var enrolling = false;

  function t(key, fallback, params) {
    return api && typeof api.t === "function" ? api.t(key, fallback, params) : fallback;
  }

  function courseList() {
    return api && typeof api.getCourses === "function" ? api.getCourses() : [];
  }

  function progressOf(course) {
    var value = course && course.progress != null ? Number(course.progress) : 0;
    return isFinite(value) ? Math.max(0, Math.min(100, value)) : 0;
  }

  function isEnrolled(course) {
    return Boolean(course && (course.enrolled === true || course.enrollment_id || progressOf(course) > 0));
  }

  function isCompleted(course) {
    return Boolean(course && (course.completed === true || progressOf(course) >= 100));
  }

  function setPreviewStatus(message, isError) {
    var node = document.getElementById("la-preview-status");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", Boolean(isError));
  }

  function renderContinue() {
    var section = document.getElementById("la-continue");
    if (!section) return;
    var candidates = courseList().filter(function (course) {
      return isEnrolled(course) && !isCompleted(course);
    });
    candidates.sort(function (a, b) { return progressOf(b) - progressOf(a); });
    var course = candidates[0];
    if (!course) {
      section.hidden = true;
      return;
    }
    section.hidden = false;
    var pct = progressOf(course);
    var title = document.getElementById("la-continue-title");
    var meta = document.getElementById("la-continue-meta");
    var progress = document.getElementById("la-continue-progress");
    var fill = document.getElementById("la-continue-fill");
    if (title) title.textContent = course.title || "";
    if (meta) {
      meta.textContent = t("learn-app-continue-meta",
        "{pct}% complete · {lessons} lessons · one next action",
        { pct: Math.round(pct), lessons: course.lessons || 0 });
    }
    if (progress) progress.hidden = pct <= 0;
    if (fill) fill.style.width = pct + "%";
    var run = document.getElementById("la-continue-run");
    if (run) run.onclick = function () { previewCourse(course.id); };
  }

  function previewCourse(courseId) {
    selected = courseList().find(function (course) { return course.id === courseId; });
    if (!selected) return;
    var title = document.getElementById("la-preview-title");
    var body = document.getElementById("la-preview-body");
    if (title) title.textContent = selected.title || "Course Preview";
    var pct = progressOf(selected);
    var enrolled = isEnrolled(selected);
    var completed = isCompleted(selected);
    if (body) {
      body.innerHTML = '<div style="margin-bottom:16px"><span class="learn-app-badge ' + (selected.difficulty || "beginner") + '">' + (selected.difficulty || "beginner") + '</span> <span style="margin-left:8px;font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">' + (selected.duration || "") + " | " + (selected.lessons || 0) + " " + t("learn-app-lessons", "lessons") + "</span></div>"
        + '<p style="font-size: var(--id-text-sm);line-height:1.6;color:var(--text-secondary,var(--id-muted))">' + (selected.description || "") + "</p>"
        + '<p class="learn-app-preview-state" style="font-size: var(--id-text-xs);font-weight:600">' + (completed ? t("learn-app-state-completed", "Completed") : enrolled ? t("learn-app-state-enrolled", "Enrolled") : t("learn-app-state-not-enrolled", "Not enrolled")) + (pct > 0 ? " · " + Math.round(pct) + "%" : "") + "</p>"
        + '<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + pct + '"><div class="learn-app-progress-fill" style="width:' + pct + '%"></div></div>'
        + (selected.features ? '<div style="margin-top:16px"><h4 style="font-size: var(--id-text-xs);font-weight:600;margin:0 0 8px 0">Features</h4><div style="display:flex;flex-direction:column;gap:4px">' + (selected.features || []).map(function (feature) {
          return '<div style="font-size: var(--id-text-xs);color:var(--text-secondary,var(--id-muted))">' + api.icon(null, "check", 13) + " " + feature + "</div>";
        }).join("") + "</div></div>" : "");
    }
    var enrollBtn = document.getElementById("la-enroll-btn");
    if (enrollBtn) {
      enrollBtn.hidden = completed;
      enrollBtn.disabled = enrolled || enrolling;
      enrollBtn.textContent = enrolled ? t("learn-app-continue", "Continue") : t("learn-app-enroll", "Enroll");
      enrollBtn.onclick = function () {
        if (enrolled) { api.hideModal("la-preview-modal"); return; }
        enrollCourse();
      };
    }
    setPreviewStatus(enrolled ? t("learn-app-enroll-idempotent",
      "You are already enrolled. This lesson keeps your confirmed progress.") : "");
    api.showModal("la-preview-modal");
  }

  async function enrollCourse() {
    if (!selected || enrolling) return;
    if (isEnrolled(selected)) {
      setPreviewStatus(t("learn-app-enroll-idempotent", "You are already enrolled."));
      return;
    }
    var btn = document.getElementById("la-enroll-btn");
    enrolling = true;
    if (btn) {
      btn.disabled = true;
      btn.textContent = t("learn-app-enrolling", "Enrolling…");
    }
    setPreviewStatus(t("learn-app-enrolling", "Enrolling…"));
    var data = await api.post("/api/learn/courses/" + selected.id + "/enroll", { method: "POST" });
    enrolling = false;
    if (data) {
      selected.enrolled = true;
      selected.enrollment_id = data.id || data.enrollment_id || selected.enrollment_id;
      selected.progress = Number(data.progress_percent || data.progress || selected.progress || 0);
      setPreviewStatus(t("learn-app-enrolled-ok",
        "Enrolled. Your progress will be saved as you complete lessons."));
      api.loadCourses();
      api.loadProgress();
      if (btn) {
        btn.disabled = true;
        btn.textContent = t("learn-app-continue", "Continue");
      }
    } else {
      // Keep the preview open so the learner can retry without losing the
      // completed step; nothing is awarded on a rejected request.
      setPreviewStatus(t("learn-app-enroll-failed",
        "Enrollment was not saved. Check your session and try again."), true);
      if (btn) {
        btn.disabled = false;
        btn.textContent = t("learn-app-retry", "Retry enrollment");
      }
    }
  }

  function explainLesson() {
    if (!selected) return;
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      setPreviewStatus(t("learn-app-chat-unavailable",
        "Chat is not available here. Open Chat from the desktop to explain a lesson section."), true);
      return;
    }
    // One permitted learning resource and a section reference only: no
    // assessment answers, scores or learner records leave Learn.
    window.GBEntityChat.open({
      app: "learn",
      title: t("learn-app-explain-section", "Explain this section"),
      question: t("learn-app-explain-question", "Can you explain the main idea of this section?"),
      context: { label: t("learn-app-explain-context", "Lesson: {course} · overview", { course: selected.title || "" }) },
      resolve: function () {
        return { allowed: Boolean(selected && document.getElementById("la-preview-modal")) };
      }
    });
  }

  function init(context) {
    api = context || {};
    return {
      renderContinue: renderContinue,
      previewCourse: previewCourse,
      enrollCourse: enrollCourse,
      explainLesson: explainLesson,
      progressOf: progressOf,
      isEnrolled: isEnrolled,
      isCompleted: isCompleted,
      setPreviewStatus: setPreviewStatus
    };
  }

  window.GBLearnEnroll = {
    init: init,
    progressOf: progressOf,
    isEnrolled: isEnrolled,
    isCompleted: isCompleted
  };
})(window);
