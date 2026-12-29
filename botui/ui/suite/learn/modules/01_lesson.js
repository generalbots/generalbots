"use strict";
(function (window) {
  var pending = new Set();
  function renderLesson(lesson, selected, helpers) {
    var body = document.getElementById("la-preview-body");
    if (!body || !lesson) return;
    var { t, escapeHtml, icon, progressOf, lessonCount } = helpers;
    var total = lessonCount(selected);
    var pct = progressOf(selected);
    body.innerHTML = '<div class="learn-app-preview-meta"><span class="learn-app-badge">' + escapeHtml(t("learn-app-lesson-of", "Lesson {current} of {total}", {
      current: lesson.lesson_order,
      total: total,
    })) + '</span><span class="learn-app-preview-duration">' + escapeHtml(lesson.duration_minutes) + " " + t("learn-app-minutes", "min") + "</span></div>"
      + '<h4 class="learn-app-lesson-title">' + escapeHtml(lesson.title) + "</h4>"
      + '<p class="learn-app-lesson-body">' + escapeHtml(lesson.content || "") + "</p>"
      + '<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + Math.round(pct * 10) / 10 + '"><div class="learn-app-progress-fill" style="width:' + pct + '%"></div></div>'
      + '<div class="learn-app-lesson-actions">'
      + (lesson.completed
        ? '<span class="learn-app-lesson-done">' + icon(null, "check", 15) + " " + t("learn-app-lesson-done", "Lesson completed") + "</span>"
        : '<button type="button" class="learn-app-btn learn-app-btn-primary" onclick="window._learnApp.markLessonComplete()">' + t("learn-app-mark-complete", "Mark lesson complete") + "</button>")
      + '<button type="button" class="learn-app-btn" onclick="window._learnApp.showOutline()">' + t("learn-app-back-outline", "Back to outline") + "</button>"
      + "</div>";
    var title = document.getElementById("la-preview-title");
    if (title) title.textContent = selected.title || t("learn-app-course-preview", "Course Preview");
    var enrollBtn = document.getElementById("la-enroll-btn");
    if (enrollBtn) enrollBtn.hidden = true;
    var explain = document.getElementById("la-explain-btn");
    if (explain) explain.hidden = false;
  }

  function explainLesson(selected, openLessonId, findLesson, t, setPreviewStatus) {
    if (!selected) return;
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      setPreviewStatus(t("learn-app-chat-unavailable", "Chat is not available here. Open Chat from the desktop to explain a lesson section."), true);
      return;
    }
    var lesson = openLessonId ? findLesson(selected, openLessonId) : null;
    window.GBEntityChat.open({
      app: "learn",
      title: t("learn-app-explain-section", "Explain this section"),
      question: t("learn-app-explain-question", "Can you explain the main idea of this section?"),
      context: {
        label: lesson
          ? t("learn-app-explain-lesson-context", "Lesson: {course} · {lesson}", { course: selected.title || "", lesson: lesson.title || "" })
          : t("learn-app-explain-context", "Lesson: {course} · overview", { course: selected.title || "" }),
      },
      resolve: function () {
        return { allowed: Boolean(selected && document.getElementById("la-preview-modal")) };
      },
    });
  }

  async function save(api, url, options) {
    try {
      return await api.post(url, options);
    } catch (error) {
      return null;
    }
  }

  // The lesson PUT saves progress. Only the completion POST issues a certificate.
  async function issueCertificate(courseId, enrollmentId, context) {
    var { api, current, t, setPreviewStatus } = context;
    var url = "/api/learn/complete/" + encodeURIComponent(enrollmentId);
    if (pending.has(url)) return;
    pending.add(url);
    var button = context.button || document.getElementById("la-enroll-btn");
    if (current() && button) button.hidden = true;
    try {
      var result = await save(api, url, { method: "POST" });
      var cert = result && result.certificate;
      if (cert && typeof cert.id === "string" && cert.id.trim() && cert.course_id === courseId) {
        if (current()) setPreviewStatus(t("learn-app-course-completed", "Course completed."));
        if (api.loadProgress) api.loadProgress();
        if (api.loadCertifications) await api.loadCertifications();
        if (api.refreshPaths) api.refreshPaths();
        return;
      }
      if (!current()) return;
      if (api.lastStatus && api.lastStatus() === 409 && api.showOutline) {
        api.showOutline();
        setPreviewStatus(t("learn-app-quiz-required", "Pass the course quizzes before requesting a certificate."), true);
        return;
      }
      setPreviewStatus(t("learn-app-tab-certifications", "Certifications") + " — "
        + t("learn-app-error-request", "The request could not be completed. Please try again."), true);
      if (button) {
        button.hidden = false;
        button.disabled = false;
        button.textContent = t("gb-state-retry", "Try again");
        button.onclick = function () {
          if (current() && !button.hidden) return issueCertificate(courseId, enrollmentId, context);
        };
      }
    } finally {
      pending.delete(url);
    }
  }

  async function complete(target, lessonId, context) {
    var { api, current, t, setPreviewStatus } = context;
    var enrollmentId = target.enrollment_id;
    var url = "/api/learn/progress/" + encodeURIComponent(enrollmentId);
    if (pending.has(url)) return;
    pending.add(url);
    try {
      setPreviewStatus(t("learn-app-saving-progress", "Saving progress…"));
      var data = await save(api, url, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ lesson_id: lessonId, completed: true }),
      });
      var detail = data && data.progress;
      var lesson = detail && Array.isArray(detail.lessons)
        && detail.lessons.find(function (item) { return item && item.id === lessonId; });
      if (!lesson || lesson.completed !== true || !Number.isFinite(detail.percent)
          || detail.percent < 0 || detail.percent > 100) {
        if (current()) setPreviewStatus(t("learn-app-progress-error", "Progress was not saved. Check your session and try again."), true);
        return;
      }
      var course = context.courseById(target.id) || target;
      if (course.enrollment_id !== enrollmentId) return;
      context.applyProgress(course, detail);
      // Lesson progress can reach 100% while quizzes still block course completion.
      const quizPending = detail.percent === 100 && data.enrollment && data.enrollment.completed_at === null;
      if (quizPending) course.completed = false;
      if (current()) {
        context.select(course);
        context.renderLesson(lesson, course);
        setPreviewStatus(t("learn-app-lesson-completed", "Lesson completed. Progress: {pct}%.", { pct: Math.round(detail.percent) }));
      }
      if (api.loadCourses) api.loadCourses();
      if (api.loadProgress) api.loadProgress();
      if (detail.percent === 100 && detail.lesson_count === detail.lessons.length
          && detail.lessons_completed === detail.lesson_count
          && detail.lessons.every(function (item) { return item && item.completed === true; })) {
        if (quizPending && api.showOutline) {
          if (current()) {
            api.showOutline();
            setPreviewStatus(t("learn-app-quiz-required", "Pass the course quizzes before requesting a certificate."));
          }
          return;
        }
        await issueCertificate(target.id, enrollmentId, context);
      }
    } finally {
      pending.delete(url);
    }
  }

  window.GBLearnLesson = { issueCertificate: issueCertificate, render: renderLesson, explain: explainLesson, complete: complete };
})(window);
