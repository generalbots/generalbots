"use strict";

window.GBLearnQuizzes = function quizzes(host, course, api) {
  const { t, request, states } = api;
  const text = value => typeof value === "string" && value.trim() !== "";
  const positive = n => Number.isInteger(n) && n > 0;
  const percent = n => Number.isFinite(n) && n >= 0 && n <= 100;
  const url = id => "/api/learn/quizzes/" + encodeURIComponent(id);
  let revision = 0;

  function validResult(value, id) {
    return value && value.quiz_id === id && positive(value.attempt_number)
      && Number.isInteger(value.score) && value.score >= 0 && positive(value.max_score)
      && value.score <= value.max_score && percent(value.percentage) && typeof value.passed === "boolean";
  }

  function validQuestion(q) {
    return q && text(q.id) && text(q.text) && positive(q.points)
      && ["single_choice", "multiple_choice", "true_false"].includes(q.question_type)
      && Array.isArray(q.options) && q.options.length >= 2
      && (q.question_type !== "true_false" || q.options.length === 2)
      && q.options.every(option => option && text(option.text));
  }

  function validQuiz(q) {
    return q && text(q.id) && q.course_id === course.id && text(q.title)
      && percent(q.passing_score) && Number.isInteger(q.attempts) && q.attempts >= 0
      && (q.max_attempts == null || (positive(q.max_attempts) && q.attempts <= q.max_attempts))
      && (q.time_limit_minutes == null || positive(q.time_limit_minutes))
      && (q.expires_at == null || (q.time_limit_minutes && Number.isFinite(Date.parse(q.expires_at))))
      && typeof q.passed === "boolean"
      && (q.last_attempt == null ? !q.passed : validResult(q.last_attempt, q.id)
        && q.last_attempt.passed === q.passed && q.last_attempt.attempt_number === q.attempts)
      && Array.isArray(q.questions) && q.questions.every(validQuestion)
      && new Set(q.questions.map(item => item.id)).size === q.questions.length
      && (q.time_limit_minutes && !q.expires_at ? !q.questions.length : q.questions.length > 0);
  }

  function add(parent, tag, label) {
    const el = document.createElement(tag);
    el.textContent = label;
    return parent.appendChild(el);
  }

  function button(parent, label, action) {
    const el = add(parent, "button", label);
    el.type = "button";
    el.className = "learn-app-btn learn-app-btn-primary";
    el.addEventListener("click", action);
    return el;
  }

  function failure(status) {
    if (status === 401) return t("error-http-401", "Authentication required. Please log in.");
    if (status === 403) return t("error-permission-denied", "You do not have permission to perform this action.");
    if (status === 409) return t("learn-app-quiz-conflict", "Attempt unavailable. Refresh to check the latest result and limits.");
    return t("learn-app-error-request", "The request could not be completed. Please try again.");
  }

  function grade(result) {
    const outcome = result.passed ? t("learn-app-quiz-passed", "Passed") : t("status-failed", "Failed");
    return outcome + " · " + result.score + "/" + result.max_score + " (" + Number(result.percentage.toFixed(2)) + "%)";
  }

  function renderQuiz(card, quiz, current, onPassed) {
    card.textContent = "";
    add(card, "h4", t("learn-app-quiz", "Quiz") + " · " + quiz.title);
    const details = add(card, "p", "");
    const result = add(card, "p", "");
    result.setAttribute("role", "status");
    result.setAttribute("aria-live", "polite");
    if (quiz.last_attempt) result.textContent = grade(quiz.last_attempt);
    const controls = add(card, "div", "");
    function showDetails() {
      const parts = [
        t("learn-app-quiz-passing", "Passing score") + " " + quiz.passing_score + "%",
        t("learn-app-quiz-attempts", "Attempts") + " " + quiz.attempts + (quiz.max_attempts ? "/" + quiz.max_attempts : "")
      ];
      if (quiz.time_limit_minutes) parts.push(quiz.time_limit_minutes + " " + t("learn-app-minutes", "min"));
      if (quiz.expires_at) parts.push(t("learn-app-quiz-until", "Submit by") + " " + new Date(quiz.expires_at).toLocaleString());
      details.textContent = parts.join(" · ");
    }

    function ready() {
      showDetails();
      controls.textContent = "";
      if (quiz.passed) return;
      if (quiz.expires_at && Date.parse(quiz.expires_at) > Date.now()) {
        take();
      } else if (quiz.max_attempts && quiz.attempts >= quiz.max_attempts) {
        add(controls, "p", t("learn-app-quiz-limit", "Attempt limit reached"));
      } else {
        const start = button(controls, quiz.attempts ? t("action-retry", "Retry") : t("action-start", "Start"), async () => {
          if (start.disabled || !current()) return;
          start.disabled = true;
          const { data, status } = await request(url(quiz.id) + "/start", { method: "POST" });
          if (!current()) return;
          if (!validQuiz(data) || data.id !== quiz.id || data.passed || !data.questions.length) {
            result.textContent = failure(status);
            start.disabled = false;
            if (status === 409) refreshInstead();
            return;
          }
          quiz = data;
          take();
          const first = controls.querySelector("input");
          if (first) first.focus();
        });
      }
    }

    function refreshInstead() {
      controls.textContent = "";
      button(controls, t("action-refresh", "Refresh"), load);
    }

    function take() {
      controls.textContent = "";
      showDetails();
      const form = window.GBLearnQuizForm(quiz.questions, t, async answers => {
        if (!current()) return null;
        if (quiz.expires_at && Date.parse(quiz.expires_at) <= Date.now()) {
          result.textContent = failure(409);
          refreshInstead();
          return null;
        }
        const { data, status } = await request(url(quiz.id) + "/attempts", {
          method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ answers })
        });
        if (!current()) return null;
        const expected = quiz.attempts + (quiz.time_limit_minutes ? 0 : 1);
        if (!validResult(data, quiz.id) || data.attempt_number !== expected) {
          if (status === 409) {
            result.textContent = failure(status);
            refreshInstead();
          }
          return { ok: false, message: failure(status) };
        }
        quiz = Object.assign({}, quiz, { attempts: data.attempt_number, passed: data.passed, expires_at: null });
        result.textContent = grade(data);
        ready();
        result.tabIndex = -1;
        result.focus();
        if (data.passed) {
          onPassed();
          api.loadCourses();
        }
        api.loadProgress();
        return { ok: true, message: result.textContent };
      });
      controls.appendChild(form);
    }
    ready();
  }

  async function load() {
    const token = ++revision;
    const current = () => token === revision && host.isConnected !== false;
    states.loading(host, "cards");
    const { data, status } = await request("/api/learn/courses/" + encodeURIComponent(course.id) + "/quizzes");
    if (!current()) return;
    if (!Array.isArray(data) || !data.every(validQuiz) || new Set(data.map(q => q.id)).size !== data.length) {
      return api.error(host, load, status);
    }
    host.textContent = "";
    if (!data.length) {
      add(host, "p", t("learn-app-quiz", "Quiz") + " · " + t("gb-state-empty-title", "Nothing here yet"));
      return;
    }
    const remaining = new Set(data.filter(quiz => !quiz.passed).map(quiz => quiz.id));
    function checkCompletion() {
      if (!remaining.size && course.enrollment_id && course.progress === 100) {
        api.offerCertificate(host, course, current);
      }
    }
    for (const quiz of data) {
      renderQuiz(add(host, "section", ""), quiz, current, () => {
        remaining.delete(quiz.id);
        checkCompletion();
      });
    }
    checkCompletion();
  }
  return load();
};
