"use strict";

window.GBLearnPathCard = function pathCard(path, catalog, preview, t) {
  const card = document.createElement("section");
  card.className = "learn-app-creator";
  const title = document.createElement("h3");
  title.textContent = path.name;
  card.appendChild(title);
  if (path.description) {
    const description = document.createElement("p");
    description.textContent = path.description;
    card.appendChild(description);
  }
  const courses = path.courses.slice().sort((a, b) => a.course_order - b.course_order);
  const required = courses.filter(course => course.is_required);
  const counted = required.length ? required : courses;
  const progress = document.createElement("progress");
  progress.setAttribute("aria-label", path.name);
  progress.max = counted.length;
  progress.value = counted.filter(course => course.completed).length;
  const value = document.createElement("span");
  value.textContent = (path.completed ? t("learn-app-completed", "Completed") : t("learn-app-tab-progress", "Progress"))
    + " · " + progress.value + "/" + progress.max;
  card.appendChild(value);
  card.appendChild(progress);
  const steps = document.createElement("ol");
  for (const course of courses) {
    const step = document.createElement("li");
    const next = course.course_id === path.next_course_id;
    const open = document.createElement("button");
    open.type = "button";
    open.className = "learn-app-btn" + (next ? " learn-app-btn-primary" : "");
    open.textContent = (next ? t("action-next", "Next") + " · " : "") + course.title;
    if (next) step.setAttribute("aria-current", "step");
    open.disabled = !catalog.some(item => item.id === course.course_id);
    open.addEventListener("click", () => preview(course.course_id));
    step.appendChild(open);
    const state = document.createElement("span");
    state.className = "learn-app-badge" + (course.completed ? " earned" : "");
    const labels = [course.is_required ? t("label-required", "Required") : t("label-optional", "Optional")];
    if (course.completed) labels.push(t("learn-app-completed", "Completed"));
    if (open.disabled) labels.push(t("learn-app-status-unavailable", "Unavailable"));
    state.textContent = labels.join(" · ");
    step.appendChild(state);
    steps.appendChild(step);
  }
  card.appendChild(steps);
  return card;
};
