"use strict";
/*
 * #3799 — visual shell for the shared Office task dialog.
 *
 * Kept beside office-task-dialog.js so the behaviour file stays small. All
 * colours, spacing, radii, shadows and focus rings are identity tokens; the
 * shell is a grid with a fixed header/footer and a scrolling body.
 */
var GBOfficeTaskDialogStyle = window.GBOfficeTaskDialogStyle || (function () {
  var STYLE_ID = "gb-office-task-style";

  function ensureStyle() {
    if (!document || !document.body || document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      ".office-task-layer{position:fixed;inset:0;z-index:calc(var(--z-system,2000) + 120);display:flex;align-items:center;justify-content:center;padding:var(--id-space-4);background:color-mix(in srgb,var(--id-ink) 38%,transparent);overscroll-behavior:contain;}",
      ".office-task{box-sizing:border-box;display:grid;grid-template-rows:auto minmax(0,1fr) auto;inline-size:min(34rem,calc(100% - 1rem));padding:0;max-block-size:calc(100vh - 32px);max-block-size:calc(100dvh - 32px);margin:auto;background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-card);box-shadow:var(--id-shadow-float);font-family:var(--id-font-sans);font-size:var(--id-text-sm);}",
      ".office-task[open]{position:fixed;inset:0;}",
      ".office-task:not([open]){display:none;}",
      ".office-task:focus{outline:none;}",
      ".office-task::backdrop{background:color-mix(in srgb,var(--id-ink) 38%,transparent);}",
      ".office-task-layer .office-task{position:relative;inset:auto;margin:0;inline-size:min(34rem,100%);}",
      ".office-task__header{display:flex;align-items:flex-start;gap:var(--id-space-2);padding:var(--id-space-4);border-block-end:1px solid var(--id-line);}",
      ".office-task__title{flex:1;min-inline-size:0;margin:0;font-size:var(--id-text-md);font-weight:600;line-height:1.3;overflow-wrap:anywhere;}",
      ".office-task__close{flex:none;min-block-size:44px;min-inline-size:44px;padding:0;background:transparent;color:var(--id-muted);border:1px solid transparent;border-radius:var(--id-radius-control);font:inherit;font-size:var(--id-text-lg);line-height:1;cursor:pointer;}",
      ".office-task__close:hover{background:var(--id-hover-bg);color:var(--id-ink);}",
      ".office-task__body{min-block-size:0;overflow:auto;overscroll-behavior:contain;display:flex;flex-direction:column;gap:var(--id-space-3);padding:var(--id-space-4);}",
      ".office-task__description{margin:0;color:var(--id-text);line-height:1.5;white-space:pre-line;overflow-wrap:anywhere;}",
      ".office-task__details{margin:0;color:var(--id-muted);line-height:1.5;}",
      ".office-task__details summary{cursor:pointer;font-weight:600;}",
      ".office-task__details p{margin:var(--id-space-2) 0 0;overflow-wrap:anywhere;}",
      ".office-task__field{display:flex;flex-direction:column;gap:var(--id-space-1);min-inline-size:0;}",
      ".office-task__field label{font-weight:600;}",
      ".office-task__field :is(input,select,textarea){box-sizing:border-box;inline-size:100%;min-block-size:44px;padding:0 var(--id-space-2);background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-control);font:inherit;}",
      ".office-task__field textarea{min-block-size:88px;padding-block:var(--id-space-2);resize:vertical;}",
      ".office-task__field :is(input,select,textarea):focus-visible{outline:none;border-color:var(--id-accent);box-shadow:var(--id-focus);}",
      ".office-task__field :is(input,select,textarea)[aria-invalid=\"true\"]{border-color:var(--id-danger);}",
      ".office-task__hint,.office-task__field-error{margin:0;line-height:1.4;overflow-wrap:anywhere;}",
      ".office-task__hint{color:var(--id-muted);}",
      ".office-task__field-error{color:var(--id-danger-text);}",
      ".office-task__status{margin:0;min-block-size:0;color:var(--id-danger-text);line-height:1.4;overflow-wrap:anywhere;}",
      ".office-task__footer{display:flex;justify-content:flex-end;gap:var(--id-space-2);flex-wrap:wrap;padding:var(--id-space-4);padding-block-end:max(var(--id-space-4),env(safe-area-inset-bottom));border-block-start:1px solid var(--id-line);}",
      ".office-task__footer button{box-sizing:border-box;min-block-size:44px;min-inline-size:44px;padding:0 var(--id-space-4);border:1px solid var(--id-line);border-radius:var(--id-radius-control);background:var(--id-surface-solid);color:var(--id-ink);font:inherit;font-weight:600;cursor:pointer;}",
      ".office-task__footer button:hover{background:var(--id-hover-bg);}",
      ".office-task__footer button:focus-visible{outline:none;box-shadow:var(--id-focus);}",
      ".office-task__footer button[disabled]{cursor:default;opacity:.6;}",
      ".office-task__footer .office-task__primary{background:var(--id-accent);border-color:var(--id-accent);color:var(--id-on-accent);}",
      ".office-task__footer .office-task__primary:hover{background:var(--id-accent-hover);}",
      ".office-task__footer .office-task__primary--danger{background:var(--id-danger);border-color:var(--id-danger);color:var(--id-surface-solid);}",
      "@media (max-width:520px){.office-task__footer{flex-direction:column-reverse;}.office-task__footer button{inline-size:100%;white-space:normal;}}",
      "@media (max-width:480px){.office-task[open]{margin:auto auto 0;inline-size:100%;max-inline-size:100%;}}",
      "@media (prefers-reduced-motion:reduce){.office-task{animation:none;transition:none;}}",
    ].join("");
    (document.head || document.body).appendChild(style);
  }

  return { ensureStyle: ensureStyle };
})();

window.GBOfficeTaskDialogStyle = GBOfficeTaskDialogStyle;
