"use strict";
/**
 * 10o_engine_gpu.js - Does the local model use the graphics card?
 *
 * The runtime status (/api/llm/config local_runtime, /api/llm/runtime/status)
 * carries `gpu`: the NVIDIA card that answers on this machine (present, name),
 * the backend of the engine on disk (engine_variant: cpu, cuda, vulkan, null)
 * and whether the running model loaded the graphics backend (in_use: true,
 * false, null when no model runs or it cannot tell). An older server sends no
 * `gpu`: nothing here shows. Used by the "Motor local" section (10b) and the
 * "Seu computador" card (10d).
 */
(function () {
var A = window.GBAssistant;
function tr(pt, en) { return (A.locale || "").startsWith("pt") ? pt : en; }
function esc(s) { return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }

function gpuOf(lr) { var g = lr && lr.gpu; return g && g.present ? g : null; }
function onCard(g) { return g.engine_variant === "cuda" || g.engine_variant === "vulkan"; }
function cardName(g) { return g.name || tr("de vídeo", "graphics"); }

/** What the server would install now is the graphics-card build: an update is
 *  on offer and its download carries the NVIDIA runtime (the processor build
 *  is under 300 MB; an unknown size does not rule it out). */
function cardBuildOffered(lr) {
  var n = Number((lr.install_info || {}).download_size_bytes) || 0;
  return !!lr.update_available && (n === 0 || n >= 300000000);
}

/** The card is there, the installed engine is the processor build and the
 *  card's build can be installed. */
function cpuOnly(lr) { var g = gpuOf(lr); return !!g && g.engine_variant === "cpu" && cardBuildOffered(lr); }

function ok(text) { return '<p class="gb-of-hint"><b class="gb-of-ok">✓</b> ' + esc(text) + '</p>'; }
function warn(text) { return '<p class="gb-set-warn">' + esc(text) + '</p>'; }

/** The lines of the "Motor local" section; `size`/`host` size the CPU case's
 *  install button, the same one (#gbInstallRuntime) as an engine update. */
function engineHtml(lr, size, host) {
  var g = gpuOf(lr);
  if (!g || !g.engine_variant) { return ""; }
  if (g.engine_variant === "cpu") {
    if (!cardBuildOffered(lr)) {
      return warn(tr("O motor local usa o processador: o driver da NVIDIA não informou CUDA 12 ou mais novo. Atualize o driver da placa %c para o motor usá-la.",
        "The local engine uses the processor: the NVIDIA driver did not report CUDA 12 or newer. Update the driver of the %c card so the engine can use it.").replace("%c", cardName(g)));
    }
    return warn(tr("Este computador tem a placa %c, mas o motor local instalado usa só o processador, e as respostas ficam lentas.",
        "This computer has the %c card, but the installed local engine uses only the processor, so answers are slow.").replace("%c", cardName(g))) +
      '<div class="gb-of-row"><button class="gb-of-btn pri" id="gbInstallRuntime" data-update="1" data-size="' + esc(size) + '" data-host="' + esc(host) + '">' +
      esc(tr("Instalar o motor para a placa de vídeo", "Install the engine for the graphics card")) + '</button></div>';
  }
  if (!onCard(g)) { return ""; }
  if (g.in_use === true) { return ok(tr("Placa de vídeo em uso: %c", "Graphics card in use: %c").replace("%c", cardName(g))); }
  if (g.in_use === false) {
    return warn(tr("O modelo está rodando só no processador, sem usar a placa %c.", "The model is running on the processor only, without the %c card.").replace("%c", cardName(g)));
  }
  return ok(tr("Motor para a placa de vídeo instalado (%c).", "Engine for the graphics card installed (%c).").replace("%c", cardName(g)));
}

/** The graphics card cell's second line in "Seu computador", or "" to keep the old one. */
function cardLine(lr) {
  var g = gpuOf(lr);
  if (!g || !g.engine_variant) { return ""; }
  if (g.engine_variant === "cpu") {
    return '<span class="s">– ' + esc(tr("O motor local instalado usa só o processador", "The installed local engine uses only the processor")) + '</span>';
  }
  if (!onCard(g)) { return ""; }
  if (g.in_use === false) {
    return '<span class="s">– ' + esc(tr("O modelo está rodando só no processador", "The model is running on the processor only")) + '</span>';
  }
  return '<span class="s ok">✓ ' + esc(g.in_use === true ? tr("O modelo usa a placa", "The model uses the card")
    : tr("O motor local usa a placa", "The local engine uses the card")) + '</span>';
}

A._engineGpu = { cpuOnly: cpuOnly, engineHtml: engineHtml, cardLine: cardLine };
})();
