"use strict";
(function (window) {
  if (window.GBLearnPreview) return;

  function render(course, context) {
    if (!course || !context) return;
    var t = context.t;
    var pct = context.progressOf(course);
    var enrolled = context.isEnrolled(course);
    var completed = context.isCompleted(course);
    var next = context.currentLesson(course);
    var state = completed ? t("learn-app-state-completed", "Completed")
      : enrolled ? t("learn-app-state-enrolled", "Enrolled")
        : t("learn-app-state-not-enrolled", "Not enrolled");
    if (next && enrolled) state += " · " + t("learn-app-lesson-of", "Lesson {current} of {total}", { current: next.lesson_order, total: context.lessonCount(course) });
    var title = document.getElementById("la-preview-title");
    var body = document.getElementById("la-preview-body");
    if (title) title.textContent = course.title || t("learn-app-course-preview", "Course Preview");
    if (body) {
      body.innerHTML = '<div class="learn-app-preview-meta"><span class="learn-app-badge ' + (course.difficulty || "beginner") + '">' + context.escapeHtml(course.difficulty || "beginner") + "</span>"
        + '<span class="learn-app-preview-duration">' + context.escapeHtml(course.duration || "") + " | " + context.lessonCount(course) + " " + (Number(context.lessonCount(course)) === 1 ? t("learn-app-lesson", "Lesson") : t("learn-app-lessons", "lessons")) + "</span></div>"
        + '<p class="learn-app-preview-desc">' + context.escapeHtml(course.description || "") + "</p>"
        + '<p class="learn-app-preview-state">' + state + (pct > 0 ? " · " + Math.round(pct) + "%" : "") + "</p>"
        + '<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + Math.round(pct * 10) / 10 + '"><div class="learn-app-progress-fill" style="width:' + pct + '%"></div></div>'
        + '<h4 class="learn-app-outline-heading">' + t("learn-app-course-outline", "Course outline") + "</h4>"
        + context.outlineHtml(course)
        + (Array.isArray(course.features) && course.features.length ? '<div class="learn-app-preview-features"><h4>' + t("learn-app-features", "Features") + "</h4>" + course.features.map(function (feature) {
          return '<div class="learn-app-preview-feature">' + context.icon(null, "check", 13) + " " + context.escapeHtml(feature) + "</div>";
        }).join("") + "</div>" : "");
    }
    if (body && enrolled && window._learnApp && window._learnApp.showQuizzes) {
      window._learnApp.showQuizzes(body, course);
    }
    var enrollBtn = document.getElementById("la-enroll-btn");
    if (enrollBtn) {
      enrollBtn.hidden = completed || (enrolled && pct === 100);
      if (context.isPending(course.id)) {
        enrollBtn.disabled = true;
        enrollBtn.textContent = t("learn-app-enrolling", "Enrolling…");
      } else if (enrolled) {
        enrollBtn.disabled = false;
        var order = next ? next.lesson_order : 0;
        enrollBtn.textContent = order ? t("learn-app-resume-lesson", "Resume lesson {order}", { order: order }) : t("learn-app-review", "Review");
        enrollBtn.onclick = function () { context.resumeCourse(course.id); };
      } else {
        enrollBtn.disabled = false;
        enrollBtn.textContent = t("learn-app-enroll", "Enroll");
        enrollBtn.onclick = context.enrollCourse;
      }
    }
    var explain = document.getElementById("la-explain-btn");
    if (explain) explain.hidden = !enrolled;
    context.setPreviewStatus(enrolled
      ? t("learn-app-enroll-idempotent", "You are already enrolled. This lesson keeps your confirmed progress.")
      : t("learn-app-enroll-first", "Enroll to open a lesson and keep your progress."));
  }

  window.GBLearnPreview = { render: render };
})(window);
