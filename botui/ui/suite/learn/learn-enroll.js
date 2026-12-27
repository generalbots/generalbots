"use strict";

/* #3536 — Continue learning, enrollment state and the retryable enroll flow,
 * plus lesson-level resume. Kept out of learn-app.js so the console file stays
 * under the 450-line limit.
 *
 * Progress is never computed here: the server returns the completed lesson
 * count and percentage, and the console only renders it. */
(function (window) {
  if (window.GBLearnEnroll) return;
  var api = null;
  var selected = null;
  var openLessonId = null;
  var unenrolling = false;
  var previewGeneration = 0;
  var outlineActionsBound = false;
  var pendingEnrollments = Object.create(null);
  var enrollmentSequences = Object.create(null);
  function t(key, fallback, params) {
    return api && typeof api.t === "function" ? api.t(key, fallback, params) : fallback;
  }
  function courseList() {
    return api && typeof api.getCourses === "function" ? api.getCourses() : [];
  }
  function courseById(courseId) {
    return courseList().find(function (course) { return course.id === courseId; }) || null;
  }
  function courseKey(courseId) {
    return String(courseId);
  }
  function previewVisible() {
    var modal = document.getElementById("la-preview-modal");
    return Boolean(modal && modal.style.display !== "none");
  }
  function isCurrentPreview(courseId, generation) {
    return Boolean(selected && selected.id === courseId && previewGeneration === generation && previewVisible());
  }
  function isCurrentCoursePreview(courseId) {
    return Boolean(selected && selected.id === courseId && previewVisible());
  }
  function invalidatePreview() {
    previewGeneration += 1;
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
  function lessonsOf(course) {
    return course && Array.isArray(course.lessons) ? course.lessons : [];
  }
  function lessonCount(course) {
    if (course && course.lesson_count != null) return Number(course.lesson_count) || 0;
    return lessonsOf(course).length;
  }
  function findLesson(course, lessonId) {
    return lessonsOf(course).find(function (lesson) { return lesson.id === lessonId; }) || null;
  }
  function currentLesson(course) {
    if (!course) return null;
    var id = course.current_lesson_id;
    if (id) {
      var found = findLesson(course, id);
      if (found) return found;
    }
    return lessonsOf(course).find(function (lesson) { return !lesson.completed; }) || null;
  }
  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (character) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[character];
    });
  }
  function icon(name, fallback, size) {
    if (api && typeof api.icon === "function") return api.icon(name, fallback, size);
    return "";
  }
  function setPreviewStatus(message, isError) {
    var node = document.getElementById("la-preview-status");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", Boolean(isError));
  }
  function applyProgress(course, detail) {
    if (!course || !detail) return;
    var rawPercent = Number(detail.percent);
    var percent = isFinite(rawPercent)
      ? Math.max(0, Math.min(100, rawPercent))
      : progressOf(course);
    course.lessons = Array.isArray(detail.lessons) ? detail.lessons : course.lessons;
    course.lesson_count = detail.lesson_count;
    course.lessons_completed = detail.lessons_completed;
    course.current_lesson_id = detail.current_lesson_id;
    course.current_lesson_order = detail.current_lesson_order;
    course.progress = percent;
    course.completed = percent >= 100;
    // #3536 — keep the catalog entry on the same fresh object; a catalog refresh
    // already in flight may still hold the old lesson position.
    if (api && typeof api.upsertCourse === "function") api.upsertCourse(course);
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
    var next = currentLesson(course);
    var title = document.getElementById("la-continue-title");
    var meta = document.getElementById("la-continue-meta");
    var progress = document.getElementById("la-continue-progress");
    var fill = document.getElementById("la-continue-fill");
    if (title) title.textContent = course.title || "";
    if (meta) {
      var lessons = lessonCount(course);
      meta.textContent = next
        ? t("learn-app-continue-meta-lesson", "{pct}% complete · lesson {lesson} of {lessons}", {
          pct: Math.round(pct),
          lesson: next.lesson_order,
          lessons: lessons,
        })
        : t("learn-app-continue-meta", "{pct}% complete · {lessons} lessons · one next action", {
          pct: Math.round(pct),
          lessons: lessons,
        });
    }
    if (progress) progress.hidden = pct <= 0;
    if (fill) fill.style.width = pct + "%";
    var run = document.getElementById("la-continue-run");
    if (run) run.onclick = function () { resumeCourse(course.id); };
  }

  function outlineHtml(course) {
    var lessons = lessonsOf(course);
    if (lessons.length === 0) {
      return '<p class="learn-app-outline-empty">' + t("learn-app-no-lessons", "This course has no lessons yet.") + "</p>";
    }
    return '<div class="learn-app-outline" role="list">' + lessons.map(function (lesson) {
      var classes = "learn-app-outline-item";
      if (lesson.completed) classes += " is-complete";
      if (lesson.current) classes += " is-current";
      var marker = lesson.completed ? icon(null, "check", 14) : escapeHtml(lesson.lesson_order);
      return '<div role="listitem"><button type="button" class="' + classes + '" aria-current="' + (lesson.current ? "step" : "false") + '" data-learn-lesson-id="' + escapeHtml(lesson.id) + '">'
        + '<span class="learn-app-outline-index" aria-hidden="true">' + marker + "</span>"
        + '<span class="learn-app-outline-title">' + escapeHtml(lesson.title) + "</span>"
        + '<span class="learn-app-outline-duration">' + escapeHtml(lesson.duration_minutes) + " " + t("learn-app-minutes", "min") + "</span>"
        + "</button></div>";
    }).join("") + "</div>";
  }

  function renderPreview(course) {
    if (window.GBLearnPreview && typeof window.GBLearnPreview.render === "function") {
      window.GBLearnPreview.render(course, {
        t: t,
        progressOf: progressOf,
        isEnrolled: isEnrolled,
        isCompleted: isCompleted,
        currentLesson: currentLesson,
        lessonCount: lessonCount,
        outlineHtml: outlineHtml,
        escapeHtml: escapeHtml,
        icon: icon,
        isPending: function (courseId) { return Boolean(pendingEnrollments[courseKey(courseId)]); },
        resumeCourse: resumeCourse,
        enrollCourse: enrollCourse,
        setPreviewStatus: setPreviewStatus,
      });
    }
  }

  function previewCourse(courseId) {
    previewGeneration += 1;
    selected = courseList().find(function (course) { return course.id === courseId; });
    if (!selected) return;
    openLessonId = null;
    renderPreview(selected);
    api.showModal("la-preview-modal");
  }

  function renderLesson(lesson, detail) {
    var body = document.getElementById("la-preview-body");
    if (!body || !lesson) return;
    var total = detail && detail.lesson_count != null ? detail.lesson_count : lessonCount(selected);
    var pct = detail ? Number(detail.percent) || 0 : progressOf(selected);
    body.innerHTML = '<div class="learn-app-preview-meta"><span class="learn-app-badge">' + t("learn-app-lesson-of", "Lesson {current} of {total}", {
      current: lesson.lesson_order,
      total: total,
    }) + '</span><span class="learn-app-preview-duration">' + escapeHtml(lesson.duration_minutes) + " " + t("learn-app-minutes", "min") + "</span></div>"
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

  async function completeEnrollment(target, targetId, generation, sequence) {
    var key = courseKey(targetId);
    var data = null;
    try {
      data = await api.post("/api/learn/courses/" + encodeURIComponent(targetId) + "/enroll", { method: "POST" });
    } catch (error) {
      data = null;
    }
    if (enrollmentSequences[key] !== sequence) return null;

    var course = courseById(targetId) || target;
    if (data) {
      course.enrolled = true;
      course.enrollment_id = data.id || data.enrollment_id || course.enrollment_id;
      course.progress = Number(data.progress_percent || data.progress || course.progress || 0);
      var next = lessonsOf(course).find(function (lesson) { return !lesson.completed; }) || null;
      course.current_lesson_id = next ? next.id : course.current_lesson_id;
      if (typeof api.upsertCourse === "function") api.upsertCourse(course);
      delete pendingEnrollments[key];
      if (isCurrentCoursePreview(targetId)) {
        selected = course;
        renderPreview(course);
        if (previewGeneration === generation) {
          setPreviewStatus(t("learn-app-enrolled-ok", "Enrolled. Your progress will be saved as you complete lessons."));
        }
      }
      if (api && typeof api.loadCourses === "function") api.loadCourses();
      if (api && typeof api.loadProgress === "function") api.loadProgress();
      return course;
    }

    // Keep the matching preview open so the learner can retry; another preview
    // must never inherit this request's failure state.
    delete pendingEnrollments[key];
    if (isCurrentCoursePreview(targetId)) {
      var btn = document.getElementById("la-enroll-btn");
      setPreviewStatus(t("learn-app-enroll-failed", "Enrollment was not saved. Check your session and try again."), true);
      if (btn) {
        btn.disabled = false;
        btn.textContent = t("learn-app-retry", "Retry enrollment");
        btn.onclick = function () { enrollCourse(); };
      }
    }
    return null;
  }

  function enrollCourse() {
    if (!selected) return null;
    var target = selected;
    var targetId = target.id;
    var generation = previewGeneration;
    var key = courseKey(targetId);
    if (isEnrolled(target)) {
      if (isCurrentPreview(targetId, generation)) setPreviewStatus(t("learn-app-enroll-idempotent", "You are already enrolled."));
      return Promise.resolve(target);
    }
    if (pendingEnrollments[key]) return pendingEnrollments[key];

    var sequence = (enrollmentSequences[key] || 0) + 1;
    enrollmentSequences[key] = sequence;
    if (isCurrentPreview(targetId, generation)) {
      var btn = document.getElementById("la-enroll-btn");
      if (btn) {
        btn.disabled = true;
        btn.textContent = t("learn-app-enrolling", "Enrolling…");
      }
      setPreviewStatus(t("learn-app-enrolling", "Enrolling…"));
    }
    var request = completeEnrollment(target, targetId, generation, sequence);
    pendingEnrollments[key] = request;
    return request;
  }

  async function unenrollCourse(courseId) {
    var course = courseId ? courseList().find(function (entry) { return entry.id === courseId; }) : selected;
    // Only an enrolled course can be left, and only once at a time.
    if (!course || !isEnrolled(course) || unenrolling) return null;
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      var confirmed = await window.GBModal.confirm(t("learn-app-unenroll-confirm", "Leave {course}? Your progress in this course will be removed.", {
        course: course.title || "",
      }), {
        title: t("learn-app-unenroll-title", "Leave course"),
        confirmLabel: t("learn-app-unenroll", "Unenroll"),
        cancelLabel: t("action-cancel", "Cancel"),
        destructive: true,
      });
      if (confirmed !== true) return null;
    }
    unenrolling = true;
    setPreviewStatus(t("learn-app-unenrolling", "Leaving course…"));
    var data = null;
    try {
      data = await api.post("/api/learn/courses/" + course.id + "/enroll", { method: "DELETE" });
    } catch (error) {
      data = null;
    } finally {
      unenrolling = false;
    }
    if (!data) {
      // Nothing was removed on a rejected request: the card must stay Enrolled.
      setPreviewStatus(t("learn-app-unenroll-failed", "The course could not be left. Check your session and try again."), true);
      return null;
    }
    course.enrolled = false;
    course.enrollment_id = null;
    course.progress = 0;
    course.completed = false;
    course.lessons_completed = 0;
    course.current_lesson_id = null;
    course.current_lesson_order = null;
    if (typeof api.upsertCourse === "function") api.upsertCourse(course);
    setPreviewStatus(t("learn-app-unenrolled-ok", "You left the course. You can enroll again at any time."));
    api.loadCourses();
    api.loadProgress();
    return course;
  }

  async function openLesson(lessonId) {
    var target = selected;
    if (!target) return;
    var targetId = target.id;
    var generation = previewGeneration;
    var lesson = findLesson(target, lessonId);
    if (!lesson) return;
    api.showModal("la-preview-modal");
    if (!isEnrolled(target)) {
      setPreviewStatus(t("learn-app-enroll-first", "Enroll to open this lesson and keep your progress."), true);
      return;
    }
    var enrollmentId = target.enrollment_id;
    if (!enrollmentId) {
      var enrolled = await enrollCourse();
      if (!enrolled || !enrolled.enrollment_id || !isCurrentPreview(targetId, generation)) return;
      enrollmentId = enrolled.enrollment_id;
    }
    if (!isCurrentPreview(targetId, generation)) return;
    openLessonId = lessonId;
    setPreviewStatus(t("learn-app-opening-lesson", "Opening lesson…"));
    var data = null;
    try {
      data = await api.post("/api/learn/progress/" + encodeURIComponent(enrollmentId), {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ lesson_id: lessonId, completed: false }),
      });
    } catch (error) {
      data = null;
    }
    var course = courseById(targetId) || target;
    if (!data || !data.progress) {
      if (isCurrentPreview(targetId, generation)) {
        setPreviewStatus(t("learn-app-progress-error", "Progress was not saved. Check your session and try again."), true);
      }
      return;
    }
    applyProgress(course, data.progress);
    if (!isCurrentPreview(targetId, generation)) return;
    selected = course;
    var updated = findLesson(course, lessonId) || lesson;
    renderLesson(updated, data.progress);
    setPreviewStatus(t("learn-app-progress-saved", "Progress saved."));
    if (api && typeof api.loadCourses === "function") api.loadCourses();
  }

  async function markLessonComplete() {
    var target = selected;
    var lessonId = openLessonId;
    var targetId = target && target.id;
    var generation = previewGeneration;
    if (!target || !lessonId || !isCurrentPreview(targetId, generation)) return;
    var lesson = findLesson(target, lessonId);
    if (lesson && lesson.completed) {
      setPreviewStatus(t("learn-app-lesson-done", "Lesson completed"));
      return;
    }
    var enrollmentId = target.enrollment_id;
    if (!enrollmentId) return;
    setPreviewStatus(t("learn-app-saving-progress", "Saving progress…"));
    var data = null;
    try {
      data = await api.post("/api/learn/progress/" + encodeURIComponent(enrollmentId), {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ lesson_id: lessonId, completed: true }),
      });
    } catch (error) {
      data = null;
    }
    var course = courseById(targetId) || target;
    if (!data || !data.progress) {
      if (isCurrentPreview(targetId, generation)) {
        setPreviewStatus(t("learn-app-progress-error", "Progress was not saved. Check your session and try again."), true);
      }
      return;
    }
    applyProgress(course, data.progress);
    if (!isCurrentPreview(targetId, generation)) return;
    selected = course;
    var updated = findLesson(course, lessonId) || lesson;
    renderLesson(updated, data.progress);
    var pct = Number(data.progress.percent) || 0;
    if (pct >= 100) {
      setPreviewStatus(t("learn-app-course-completed", "Course completed."));
      if (typeof api.loadCertifications === "function") api.loadCertifications();
    } else {
      setPreviewStatus(t("learn-app-lesson-completed", "Lesson completed. Progress: {pct}%.", { pct: Math.round(pct) }));
    }
    if (api && typeof api.loadCourses === "function") api.loadCourses();
    if (api && typeof api.loadProgress === "function") api.loadProgress();
  }

  async function resumeCourse(courseId) {
    var course = courseId
      ? courseList().find(function (entry) { return entry.id === courseId; })
      : selected;
    if (!course) return;
    previewGeneration += 1;
    selected = course;
    if (!isEnrolled(course) || isCompleted(course)) {
      previewCourse(course.id);
      return;
    }
    var next = currentLesson(course);
    if (!next) {
      previewCourse(course.id);
      return;
    }
    await openLesson(next.id);
  }

  function showOutline() {
    if (!selected) return;
    previewCourse(selected.id);
  }

  function explainLesson() {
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

  function bindOutlineActions() {
    if (outlineActionsBound) return;
    outlineActionsBound = true;
    document.addEventListener("click", function (event) {
      var button = event.target && event.target.closest
        ? event.target.closest("[data-learn-lesson-id]") : null;
      if (!button) return;
      event.preventDefault();
      openLesson(button.getAttribute("data-learn-lesson-id"));
    });
  }

  function init(context) {
    api = context || {};
    bindOutlineActions();
    return {
      renderContinue: renderContinue,
      previewCourse: previewCourse,
      resumeCourse: resumeCourse,
      openLesson: openLesson,
      markLessonComplete: markLessonComplete,
      showOutline: showOutline,
      enrollCourse: enrollCourse,
      unenrollCourse: unenrollCourse,
      explainLesson: explainLesson,
      progressOf: progressOf,
      isEnrolled: isEnrolled,
      isCompleted: isCompleted,
      setPreviewStatus: setPreviewStatus,
      invalidatePreview: invalidatePreview,
    };
  }

  window.GBLearnEnroll = {
    init: init,
    progressOf: progressOf,
    isEnrolled: isEnrolled,
    isCompleted: isCompleted,
  };
})(window);
