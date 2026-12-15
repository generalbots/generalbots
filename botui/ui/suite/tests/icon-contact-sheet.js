"use strict";

(function () {
  const sheet = document.getElementById("sheet");
  const scheme = new URLSearchParams(window.location.search).get("scheme");
  if (scheme !== "light" && scheme !== "dark") {
    sheet.className = "schemes";
    for (const name of ["light", "dark"]) {
      const frame = document.createElement("iframe");
      frame.title = name + " icon samples";
      frame.src = "?scheme=" + name;
      sheet.append(frame);
    }
    return;
  }
  document.documentElement.dataset.colorScheme = scheme;

  const status = document.createElement("p");
  status.setAttribute("role", "status");
  sheet.append(status);

  const api = window.GBIcons;
  const groups = [
    ["Glyphs", api.glyphs, api.html],
    ["Commands", api.commands, api.command],
    ["Launchers", api.appIds, api.app],
  ];
  const samples = [];
  for (const [title, names, render] of groups) {
    const heading = document.createElement("h1");
    heading.textContent = title + " · " + scheme;
    const grid = document.createElement("div");
    grid.className = "samples";
    sheet.append(heading, grid);
    for (const name of names.slice().sort()) {
      const row = document.createElement("div");
      row.className = "sample";
      const button = document.createElement("button");
      button.type = "button";
      button.className = "window-dot";
      button.setAttribute("aria-label", name);
      button.innerHTML = render(name);
      const label = document.createElement("code");
      label.textContent = name;
      label.setAttribute("aria-hidden", "true");
      row.append(button, label);
      grid.append(row);
      samples.push({ button, row, name: title + "/" + name });
    }
  }

  requestAnimationFrame(function () {
    const failures = [];
    for (const { button, row, name } of samples) {
      const svg = button.querySelector("svg");
      if (!svg || svg.hasAttribute("data-icon-missing")) {
        failures.push(name + " has no catalog glyph");
        continue;
      }
      const box = svg.getBBox();
      if (box.width === 0 && box.height === 0) failures.push(name + " is blank");
      if (svg.getAttribute("aria-hidden") !== "true" || svg.getAttribute("focusable") !== "false" ||
          svg.querySelector("title, desc, [aria-label], [tabindex]")) {
        failures.push(name + " exposes decorative content");
      }
      const glyph = svg.getBoundingClientRect();
      const target = button.getBoundingClientRect();
      const cell = row.getBoundingClientRect();
      if (glyph.width !== 16 || glyph.height !== 16 || target.width !== 32 || target.height !== 32 ||
          Math.abs((glyph.left + glyph.right) - (target.left + target.right)) > 1 ||
          Math.abs((glyph.top + glyph.bottom) - (target.top + target.bottom)) > 1) {
        failures.push(name + " has mismatched glyph size or alignment");
      }
      // The identity focus shadow extends 2px outside the control.
      if (target.left - 2 < cell.left || target.right + 2 > cell.right ||
          target.top - 2 < cell.top || target.bottom + 2 > cell.bottom ||
          getComputedStyle(row).overflow !== "visible") {
        failures.push(name + " has insufficient focus clearance");
      }
    }

    if (failures.length) {
      status.textContent = "FAIL · " + failures.join(" · ");
      throw new Error(status.textContent);
    }
    status.textContent = "PASS · " + samples.length + " samples checked";
  });
})();
