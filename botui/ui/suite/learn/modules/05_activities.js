"use strict";

window.GBLearnActivities = function activities(api) {
  const { states, t, request, error } = api;
  let pathsToken = 0;
  const text = value => typeof value === "string" && value.trim().length > 0;

  function validPath(path) {
    return path && text(path.id) && text(path.name) && typeof path.completed === "boolean"
      && (path.description == null || typeof path.description === "string")
      && Array.isArray(path.courses) && path.courses.length > 0
      && path.courses.every(course => course && text(course.course_id) && text(course.title)
        && Number.isInteger(course.course_order) && typeof course.is_required === "boolean"
        && typeof course.completed === "boolean")
      && (path.completed ? path.next_course_id == null
        : path.courses.some(course => !course.completed && course.course_id === path.next_course_id));
  }

  async function loadPaths() {
    const host = document.getElementById("la-paths");
    if (!host) return;
    const token = ++pathsToken;
    states.loading(host, "cards");
    const { data, status } = await request("/api/learn/paths");
    if (token !== pathsToken || host.isConnected === false) return;
    if (!Array.isArray(data) || !data.every(validPath)) return error(host, loadPaths, status);
    if (!data.length) return states.empty(host, {
      titleKey: "gb-state-empty-title", titleFallback: "Nothing here yet"
    });
    host.textContent = "";
    for (const path of data) {
      host.appendChild(window.GBLearnPathCard(path, api.getCourses(), api.preview, t));
    }
  }

  function refreshPaths() {
    const panel = document.getElementById("la-panel-paths");
    if (panel && panel.classList.contains("active")) return loadPaths();
  }

  function offerCertificate(host, course, current) {
    const hint = document.getElementById("la-preview-status");
    if (hint && hint.textContent === t("learn-app-quiz-required", "Pass the course quizzes before requesting a certificate.")) {
      hint.textContent = "";
    }
    if (api.certified(course.id)) return;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "learn-app-btn learn-app-btn-primary";
    button.textContent = t("learn-app-quiz-certificate", "Request certificate");
    const status = document.createElement("p");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    button.onclick = () => {
      if (current() && !button.hidden) return window.GBLearnLesson.issueCertificate(course.id, course.enrollment_id, {
        api: quizApi, t, current, button, setPreviewStatus: message => { status.textContent = message; }
      });
    };
    host.appendChild(button);
    host.appendChild(status);
  }

  function showQuizzes(body, course) {
    const host = document.createElement("div");
    host.className = "learn-activities";
    body.appendChild(host);
    return window.GBLearnQuizzes(host, course, quizApi);
  }

  const quizApi = Object.assign({}, api, { offerCertificate, refreshPaths });
  return { loadPaths, refreshPaths, showQuizzes };
};
