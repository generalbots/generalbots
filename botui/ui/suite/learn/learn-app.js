"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("learn");
(function () {
  var courses = [];
  var certifications = [];
  var progress = {};
  var progressAvailable = false;
  var lastApiStatus = 0;
  var coursesToken = 0;
  var progressToken = 0;
  var certificationsToken = 0;
  var enroll = null;
  var creator = null;
  var states = window.GBLearnStates || null;

  function t(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    var value = window.gbT(key, fallback, params || {});
    if (value == null) return fallback;
    var text = String(value);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function tr(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return fallback.replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function showFeedback(message, type) {
    var el = document.getElementById("la-feedback");
    if (!el) {
      el = document.createElement("div");
      el.id = "la-feedback";
      el.style.cssText = "position:fixed;top:16px;right:16px;padding:10px 16px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);transition:opacity .3s";
      el.setAttribute("aria-atomic", "true");
      document.body.appendChild(el);
    }
    var isError = type === "error";
    el.setAttribute("role", isError ? "alert" : "status");
    el.setAttribute("aria-live", isError ? "assertive" : "polite");
    el.textContent = message;
    el.style.background = isError ? "var(--id-danger-icon)" : "var(--id-success)";
    el.style.color = "var(--id-on-accent)";
    el.style.opacity = "1";
    setTimeout(function () {
      el.style.opacity = "0";
    }, 3000);
  }

  function apiErrorMessage(status) {
    if (status === 401) return tr("error-http-401", "Authentication required. Please log in.");
    if (status === 403) return tr("learn-app-error-restricted", "You do not have permission to author learning content. Ask an administrator for access.");
    return tr("learn-app-error-request", "The request could not be completed. Please try again.");
  }

  async function readBody(response) {
    var text = await response.text();
    // Successful unenrollment returns no content.
    if (!text) return response.status === 204 ? {} : null;
    return JSON.parse(text);
  }

  async function requestData(url, options) {
    var status = 0;
    try {
      var request = (window.GBSession && typeof window.GBSession.fetch === "function")
        ? window.GBSession.fetch(url, options)
        : fetch(url, options);
      var response = await request;
      if (!response.ok) {
        status = response.status;
        throw new Error("HTTP " + response.status);
      }
      var data = await readBody(response);
      return { data: data, status: response.status };
    } catch (error) {
      return { data: null, status: status };
    }
  }

  async function apiCall(url, options) {
    var result = await requestData(url, options);
    lastApiStatus = result.data == null ? result.status : 0;
    if (result.data == null) {
      var message = result.status === 403
        ? tr("error-permission-denied", "You do not have permission to perform this action.")
        : apiErrorMessage(result.status);
      showFeedback(message, "error");
    }
    return result.data;
  }

  function progressOf(course) {
    var value = course && course.progress != null ? Number(course.progress) : 0;
    return isFinite(value) ? Math.max(0, Math.min(100, value)) : 0;
  }

  function isEnrolled(course) {
    return Boolean(course && (course.enrolled === true || course.enrollment_id || progressOf(course) > 0));
  }

  function isCompleted(course) {
    return Boolean(course && (course.completed === true || (course.completed == null && progressOf(course) >= 100)));
  }

  function upsertCourse(course) {
    if (!course) return;
    var index = courses.findIndex(function (entry) { return entry.id === course.id; });
    if (index >= 0) courses[index] = course;
    else courses.push(course);
  }

  function switchTab(tab, btn) {
    document.querySelectorAll(".learn-app-tab").forEach(function (node) {
      node.classList.remove("active");
    });
    document.querySelectorAll(".learn-app-panel").forEach(function (node) {
      node.classList.remove("active");
    });
    if (btn) btn.classList.add("active");
    var panel = document.getElementById("la-panel-" + tab);
    if (panel) panel.classList.add("active");
    if (tab === "paths" && activities) activities.loadPaths();
  }

  function updateStats() {
    var hours = document.getElementById("la-stat-hours");
    var completed = document.getElementById("la-stat-completed");
    var streak = document.getElementById("la-stat-streak");
    var badges = document.getElementById("la-stat-badges");
    var unavailable = t("learn-app-status-unavailable", "Unavailable");
    if (hours) hours.textContent = progressAvailable ? Number(progress.hours_learned).toFixed(1) : unavailable;
    if (completed) completed.textContent = progressAvailable ? progress.courses_completed : unavailable;
    if (streak) streak.textContent = progress.streak == null ? unavailable : (progress.streak + " " + t("learn-app-days", "days"));
    if (badges) {
      if (badges.removeAttribute) badges.removeAttribute("data-i18n");
      if (!Array.isArray(progress.badges)) badges.textContent = unavailable;
      else badges.textContent = (progress.badges || []).length;
    }
  }

  function learnIcon(value, fallback, size) {
    var name = (value && window.GBIcons && window.GBIcons.names.indexOf(value) >= 0) ? value : fallback;
    return window.GBIcons ? window.GBIcons.html(name, size || 16) : "";
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/\"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function jsArg(value) {
    return escapeHtml(JSON.stringify(String(value == null ? "" : value)));
  }

  function renderCourses() {
    if (enroll) enroll.renderContinue();
    var grid = document.getElementById("la-courses-grid");
    if (!grid) return;
    if (courses.length === 0) {
      if (states) {
        states.empty(grid, {
          icon: "book",
          titleKey: "learn-app-no-courses",
          titleFallback: "No Courses Available",
          descKey: "learn-app-check-back",
          descFallback: "Check back later for new content",
        });
        return;
      }
      grid.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><div class="learn-app-empty-icon" aria-hidden="true">' + learnIcon(null, "book", 34) + "</div><h3>" + t("learn-app-no-courses", "No Courses Available") + "</h3><p>" + t("learn-app-check-back", "Check back later for new content") + "</p></div>";
      return;
    }
    grid.innerHTML = courses.map(function (course) {
      var difficulty = course.difficulty === "beginner" ? "beginner" : course.difficulty === "advanced" ? "advanced" : "intermediate";
      var pct = progressOf(course);
      var enrolled = isEnrolled(course);
      var completed = isCompleted(course);
      var stateBadge = completed
        ? '<span class="learn-app-badge earned">' + t("learn-app-completed", "Completed") + "</span>"
        : enrolled
          ? '<span class="learn-app-badge">' + t("learn-app-enrolled", "Enrolled") + "</span>"
          : "";
      var action = completed
        ? t("learn-app-review", "Review")
        : enrolled && pct === 100 ? t("learn-app-quiz", "Quiz")
        : enrolled
          ? t("learn-app-continue", "Continue")
          : t("learn-app-start-course", "Start Course");
      var idArg = jsArg(course.id);
      var leave = enrolled && !completed
        ? '<button class="learn-app-btn" onclick="event.stopPropagation();window._learnApp.unenrollCourse(' + idArg + ')">' + t("learn-app-unenroll", "Unenroll") + "</button>"
        : "";
      var lessonCount = course.lesson_count != null ? course.lesson_count : (Array.isArray(course.lessons) ? course.lessons.length : 0);
      var duration = course.duration || (course.duration_minutes ? course.duration_minutes + " " + t("learn-app-minutes", "min") : "");
      return '<div class="learn-app-card" onclick="window._learnApp.previewCourse(' + idArg + ')">'
        + '<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">' + learnIcon(course.icon, "book", 18) + '</span><span class="learn-app-card-title">' + escapeHtml(course.title || "") + '</span><span class="learn-app-badge ' + difficulty + '">' + escapeHtml(course.difficulty || "") + "</span>" + stateBadge + "</div>"
        + '<div class="learn-app-card-desc">' + escapeHtml(course.description || "") + "</div>"
        + '<div class="learn-app-card-meta"><span>' + escapeHtml(duration) + "</span><span>" + escapeHtml(lessonCount) + " " + (Number(lessonCount) === 1 ? t("learn-app-lesson", "Lesson") : t("learn-app-lessons", "lessons")) + "</span><span>" + escapeHtml(course.enrolled_count || 0) + " " + t("learn-app-enrolled-count", "enrolled") + "</span></div>"
        + (pct > 0 ? '<div class="learn-app-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + Math.round(pct * 10) / 10 + '"><div class="learn-app-progress-fill" style="width:' + pct + '%"></div></div>' : "")
        + '<div class="learn-app-card-actions"><button class="learn-app-btn learn-app-btn-primary" onclick="event.stopPropagation();window._learnApp.previewCourse(' + idArg + ')">' + action + "</button>" + leave + "</div>"
        + "</div>";
    }).join("");
  }

  function renderCertifications() {
    var grid = document.getElementById("la-certs-grid");
    if (!grid) return;
    if (certifications.length === 0) {
      if (states) {
        states.empty(grid, {
          icon: "trophy",
          titleKey: "learn-app-no-certifications",
          titleFallback: "No Certifications",
          descKey: "learn-app-complete-to-earn",
          descFallback: "Complete courses to earn certifications",
        });
        return;
      }
      grid.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><div class="learn-app-empty-icon" aria-hidden="true">' + learnIcon(null, "trophy", 34) + "</div><h3>" + t("learn-app-no-certifications", "No Certifications") + "</h3><p>" + t("learn-app-complete-to-earn", "Complete courses to earn certifications") + "</p></div>";
      return;
    }
    grid.innerHTML = certifications.map(function (cert) {
      if (!cert || typeof cert !== "object") return "";
      var earned = cert.earned === true;
      var requirements = Array.isArray(cert.requirements) ? cert.requirements : [];
      return '<div class="learn-app-card">'
        + '<div class="learn-app-card-header"><span class="learn-app-card-icon" aria-hidden="true">' + learnIcon(null, earned ? "trophy" : "clipboard", 18) + '</span><span class="learn-app-card-title">' + escapeHtml(cert.name) + '</span><span class="learn-app-badge ' + (earned ? "earned" : "available") + '">' + (earned ? t("learn-app-earned", "Earned") : t("learn-app-available", "Available")) + "</span></div>"
        + '<div class="learn-app-card-desc">' + escapeHtml(cert.description) + "</div>"
        + '<div class="learn-app-checklist">' + requirements.map(function (requirement) {
          if (!requirement || typeof requirement !== "object") return "";
          return '<div class="learn-app-check ' + (requirement.completed ? "done" : "pending") + '"><span aria-hidden="true">' + learnIcon(null, requirement.completed ? "checkSquare" : "square", 15) + "</span><span>" + escapeHtml(requirement.text) + "</span></div>";
        }).join("") + "</div>"
        + (earned ? '<div class="learn-app-cert-date">' + escapeHtml(t("learn-app-earned-date", "Earned: {date}", { date: cert.earned_date || "" })) + "</div>" : "")
        + "</div>";
    }).join("");
  }

  function renderProgress() {
    var statsList = document.getElementById("la-stats-list");
    if (statsList) {
      var unavailable = t("learn-app-status-unavailable", "Unavailable");
      var stats = [
        { label: t("learn-app-hours-learned", "Hours Learned"), value: progressAvailable ? Number(progress.hours_learned).toFixed(1) + "h" : unavailable },
        { label: t("learn-app-courses-done", "Courses Done"), value: progressAvailable ? progress.courses_completed : unavailable },
        { label: t("learn-app-courses-in-progress", "Courses In Progress"), value: progressAvailable ? progress.courses_in_progress : unavailable },
        { label: t("learn-app-current-streak", "Current Streak"), value: progress.streak == null ? unavailable : (progress.streak + " " + t("learn-app-days", "days")) },
        { label: t("learn-app-longest-streak", "Longest Streak"), value: progress.longest_streak == null ? unavailable : (progress.longest_streak + " " + t("learn-app-days", "days")) },
        { label: t("learn-app-avg-session", "Avg Session"), value: progress.avg_session == null ? unavailable : (progress.avg_session + " " + t("learn-app-minutes", "min")) },
      ];
      statsList.innerHTML = stats.map(function (stat) {
        return '<div class="learn-app-stat-row"><span class="learn-app-stat-row-label">' + stat.label + '</span><span class="learn-app-stat-row-value">' + escapeHtml(stat.value) + "</span></div>";
      }).join("");
    }
    var badgesGrid = document.getElementById("la-badges-grid");
    if (badgesGrid) {
      if (!progressAvailable || !Array.isArray(progress.badges)) {
        badgesGrid.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><p>' + t("learn-app-status-unavailable", "Unavailable") + "</p></div>";
        return;
      }
      var badges = progress.badges;
      if (badges.length === 0) {
        if (states) {
          states.empty(badgesGrid, {
            titleKey: "learn-app-no-badges-yet",
            titleFallback: "No badges earned yet",
            descKey: "gb-state-empty-desc",
            descFallback: "There is nothing to show here yet.",
          });
          return;
        }
        badgesGrid.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><p>' + t("learn-app-no-badges-yet", "No badges earned yet") + "</p></div>";
        return;
      }
      badgesGrid.innerHTML = badges.map(function (badge) {
        return '<div class="learn-app-badge-item"><div class="learn-app-badge-icon" aria-hidden="true">' + learnIcon(badge.icon, "trophy", 20) + '</div><div class="learn-app-badge-name">' + escapeHtml(badge.name) + '</div>'
          + (badge.description ? '<div class="learn-app-badge-date">' + escapeHtml(badge.description) + '</div>' : '')
          + '<div class="learn-app-badge-date">' + escapeHtml(badge.date ? tr("learn-app-earned-date", "Earned: {date}", { date: badge.date }) : t('learn-app-earned', 'Earned')) + "</div></div>";
      }).join("");
    }
  }

  function showLoadError(grid, retry, status) {
    if (!states) return;
    if (status === 401 || status === 403) states.denied(grid, retry, "cards", status);
    else states.error(grid, retry, "cards");
  }

  async function loadCourses() {
    // #3536 — a slower catalog response must not overwrite a newer one; progress
    // recorded between the two requests would otherwise appear to go backwards.
    var token = ++coursesToken;
    var grid = document.getElementById("la-courses-grid");
    if (states) states.loading(grid, "cards");
    var result = await requestData("/api/learn/courses");
    var data = result.data;
    if (token !== coursesToken) return;
    if (!Array.isArray(data) || data.some(function (course) {
      return !course || typeof course.id !== "string" || !course.id.trim();
    })) {
      courses = [];
      if (activities) activities.refreshPaths();
      if (enroll) enroll.renderContinue();
      showLoadError(grid, loadCourses, result.status);
      return;
    }
    courses = data;
    renderCourses();
    if (activities) activities.refreshPaths();
  }

  async function loadCertifications() {
    var token = ++certificationsToken;
    var grid = document.getElementById("la-certs-grid");
    if (states) states.loading(grid, "cards");
    var result = await requestData("/api/learn/certifications");
    var data = result.data;
    if (token !== certificationsToken) return;
    if (!Array.isArray(data)) {
      certifications = [];
      showLoadError(grid, loadCertifications, result.status);
      return;
    }
    certifications = data;
    renderCertifications();
  }

  async function loadProgress() {
    var token = ++progressToken;
    var result = await requestData("/api/learn/progress");
    var data = result.data;
    if (token !== progressToken) return;
    var hasSummary = data && typeof data === "object" && !Array.isArray(data)
      && typeof data.hours_learned === "number" && isFinite(data.hours_learned)
      && typeof data.courses_completed === "number" && isFinite(data.courses_completed)
      && typeof data.courses_in_progress === "number" && isFinite(data.courses_in_progress);
    progressAvailable = Boolean(hasSummary);
    progress = hasSummary ? data : {};
    if (Array.isArray(progress.badges) && progress.badges.some(function (badge) {
      return !badge || typeof badge.name !== "string" || !badge.name.trim()
        || (badge.date != null && typeof badge.date !== "string");
    })) progress.badges = null;
    updateStats();
    renderProgress();
    if (!hasSummary) showLoadError(document.getElementById("la-badges-grid"), loadProgress, result.status);
  }

  function showModal(id) {
    var el = document.getElementById(id);
    if (el) el.style.display = "flex";
  }

  function hideModal(id) {
    var el = document.getElementById(id);
    if (el) el.style.display = "none";
    if (id === "la-preview-modal" && enroll && typeof enroll.invalidatePreview === "function") {
      enroll.invalidatePreview();
    }
  }

  var activities = window.GBLearnActivities && window.GBLearnActivities({
    t: t, request: requestData, states: states, error: showLoadError,
    getCourses: function () { return courses; },
    preview: enrollDelegate("previewCourse"), loadProgress: loadProgress,
    post: apiCall, loadCertifications: loadCertifications, loadCourses: loadCourses,
    certified: function (id) { return certifications.some(function (cert) { return cert && cert.course_id === id; }); },
  });

  function loadAll() {
    loadCourses();
    loadCertifications();
    loadProgress();
  }

  function delegate(name) {
    return function () {
      return creator && typeof creator[name] === "function" ? creator[name].apply(null, arguments) : undefined;
    };
  }

  function enrollDelegate(name) {
    return function () {
      return enroll && typeof enroll[name] === "function" ? enroll[name].apply(null, arguments) : undefined;
    };
  }

  creator = window.GBLearnCreator ? window.GBLearnCreator.init({
    t: t,
    post: apiCall,
    showFeedback: showFeedback,
    lastStatus: function () { return lastApiStatus; },
    messageForStatus: apiErrorMessage,
  }) : null;

  enroll = window.GBLearnEnroll ? window.GBLearnEnroll.init({
    t: t,
    getCourses: function () { return courses; },
    upsertCourse: upsertCourse,
    showOutline: enrollDelegate("showOutline"),
    refreshPaths: activities && activities.refreshPaths,
    post: apiCall,
    lastStatus: function () { return lastApiStatus; },
    icon: learnIcon,
    showModal: showModal,
    hideModal: hideModal,
    loadCourses: loadCourses,
    loadProgress: loadProgress,
    loadCertifications: loadCertifications,
  }) : null;

  window._learnApp = {
    switchTab: switchTab,
    showQuizzes: activities && activities.showQuizzes,
    previewCourse: enrollDelegate("previewCourse"),
    resumeCourse: enrollDelegate("resumeCourse"),
    openLesson: enrollDelegate("openLesson"),
    markLessonComplete: enrollDelegate("markLessonComplete"),
    showOutline: enrollDelegate("showOutline"),
    enrollCourse: enrollDelegate("enrollCourse"),
    unenrollCourse: enrollDelegate("unenrollCourse"),
    explainLesson: enrollDelegate("explainLesson"),
    createContent: delegate("createContent"),
    cancelDraft: delegate("cancelDraft"),
    requestAiSuggestion: delegate("requestAiSuggestion"),
    applyAiSuggestion: delegate("applyAiSuggestion"),
    saveDraft: delegate("saveDraft"),
    publishContent: delegate("publishContent"),
    updateContentCapability: delegate("updateContentCapability"),
    showModal: showModal,
    hideModal: hideModal,
    loadCourses: loadCourses,
    loadCertifications: loadCertifications,
    loadProgress: loadProgress,
    loadAll: loadAll,
  };

  loadAll();
})();
