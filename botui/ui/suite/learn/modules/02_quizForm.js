"use strict";
(function (window) {
  function quizForm(questions, t, submitAnswers) {
    const form = document.createElement("form");
    form.className = "learn-quiz";
    const groups = questions.map(function (question, index) {
      const group = document.createElement("fieldset");
      const legend = document.createElement("legend");
      legend.textContent = (index + 1) + ". " + question.text;
      group.appendChild(legend);
      const inputs = question.options.map(function (option, position) {
        const label = document.createElement("label");
        const input = document.createElement("input");
        input.type = question.question_type === "multiple_choice" ? "checkbox" : "radio";
        input.name = "answer-" + index;
        input.value = String(position);
        input.required = input.type === "radio";
        const text = document.createElement("span");
        text.textContent = option.text;
        label.appendChild(input);
        label.appendChild(text);
        group.appendChild(label);
        return input;
      });
      form.appendChild(group);
      return inputs;
    });
    const submit = document.createElement("button");
    submit.type = "submit";
    submit.className = "learn-app-btn learn-app-btn-primary";
    submit.textContent = t("action-submit", "Submit");
    form.appendChild(submit);
    const status = document.createElement("p");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    form.appendChild(status);

    function lock(value) {
      submit.disabled = value;
      groups.forEach(group => group.forEach(input => { input.disabled = value; }));
    }

    form.addEventListener("submit", async function (event) {
      event.preventDefault();
      if (submit.disabled) return;
      const selections = groups.map(group => group.filter(input => input.checked).map(input => Number(input.value)));
      const missing = selections.findIndex(values => values.length === 0);
      if (missing !== -1) {
        status.textContent = t("validation-required", "This field is required");
        groups[missing][0].focus();
        return;
      }
      lock(true);
      status.textContent = t("gb-state-loading", "Loading…");
      let result;
      try {
        result = await submitAnswers(Object.fromEntries(questions.map((q, i) => [q.id, selections[i]])));
      } catch {
        result = null;
      }
      if (!result || !result.ok) {
        lock(false);
        status.textContent = result && result.message || t("learn-app-error-request", "The request could not be completed. Please try again.");
        return;
      }
      status.textContent = result.message;
    });
    return form;
  }

  window.GBLearnQuizForm = quizForm;
})(window);
