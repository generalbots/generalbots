"use strict";
/**
 * 10m_settings_model_rows.js - One row of the local model table in
 * Settings > Modelo > Neste computador. Split from 10b_settings_model_local.js
 * for the 450-line limit.
 *
 * A row is the model line, then the details line, then (only while it
 * applies) a last line inside the same row with the download: bar, bytes,
 * speed, time left and Cancel; or the reason a download failed, with Try again.
 * Bar widths are set from data-w after the markup is in the page, because the
 * page's content security policy drops style attributes.
 */
(function () {
var A = window.GBAssistant;
function S() { return A._modelShared || {}; }
function esc(s){return String(s==null?"":s).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");}
function fmtBytes(b) { return A.fmtBytes(b || 0); }
function fmtEta(s){if(!s&&s!==0)return"";if(s<60)return s+"s";if(s<3600)return Math.floor(s/60)+"m "+(s%60)+"s";return Math.floor(s/3600)+"h "+Math.floor((s%3600)/60)+"m";}
function t(key) { return S().t ? S().t(key) : key; }
function tr(ptT, enT) { return A.locale && A.locale.startsWith("pt") ? ptT : enT; }

var CAPS = {
  chat: ["conversa e redação", "chat and writing"],
  reasoning: ["raciocínio passo a passo", "step-by-step reasoning"],
  multilingual: ["vários idiomas", "many languages"]
};
var WORDS = [["", ""], ["pequeno", "small"], ["compacto", "compact"], ["médio", "medium"], ["grande", "large"], ["muito grande", "very large"]];
var ICON = { dl: "M12 4v11M7 10l5 5 5-5M5 20h14", ok: "M20 6 9 17l-5-5", play: "M7 4l12 8-12 8z", warn: "M12 9v4M12 17h.01M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" };
/* The download job's error starts with a code (jobs.rs); anything else is the network. */
var DL_FAIL = {
  checksum_mismatch: ["O arquivo baixado não confere com o original e foi descartado. Tente de novo.", "The downloaded file does not match the original and was discarded. Try again."],
  checksum_unreadable: ["Não foi possível conferir o arquivo baixado. Tente de novo.", "The downloaded file could not be checked. Try again."],
  checksum_task_failed: ["Não foi possível conferir o arquivo baixado. Tente de novo.", "The downloaded file could not be checked. Try again."],
  size_mismatch: ["O arquivo baixado tem um tamanho diferente do esperado. Tente de novo.", "The downloaded file has a different size than expected. Try again."],
  models_dir_unavailable: ["A pasta dos modelos não pôde ser criada. Verifique o espaço livre no disco.", "The models folder could not be created. Check the free disk space."],
  rename_failed: ["O arquivo baixado não pôde ser gravado na pasta dos modelos. Verifique o espaço livre no disco.", "The downloaded file could not be saved in the models folder. Check the free disk space."],
  no_remote_source: ["Este modelo não tem endereço de download.", "This model has no download address."]
};

function ic(d) { return A._modelGarage ? A._modelGarage.svg(d, 13, 2.2) : ""; }
function aff(m, hw) { return A._modelMachine ? A._modelMachine.affinity(m, hw) : { pct: 0, tone: "none", label: "", why: "" }; }
function runsHere(m, hw) { var a = aff(m, hw); return a.tone === "good" || a.tone === "mid"; }
function gbs(n) { return A._modelMachine ? A._modelMachine.gb(n) : n + " GB"; }

function failText(err) {
  var code = String(err || "").split(":")[0].trim();
  var p = DL_FAIL[code] || ["O download parou: a conexão com %h falhou. Tente de novo.", "The download stopped: the connection to %h failed. Try again."];
  return tr(p[0], p[1]);
}

/* What the model does, as chips; the last one says what it cannot do. */
function capsChips(m) {
  var idx = A.locale && A.locale.startsWith("pt") ? 0 : 1;
  var words = (m.capabilities || []).map(function (c) { return CAPS[c] ? CAPS[c][idx] : ""; }).filter(Boolean);
  return words.map(function (w) { return '<span class="gb-of-cap"><b>✓</b>' + esc(w) + '</span>'; }).join("") +
    '<span class="gb-of-cap no"><b>–</b>' + esc(tr("fotos e gráficos", "photos and charts")) + '</span>';
}
function sizeLevel(m) { var b = parseFloat(String(m.params || "")) || 0; return m.server_only ? 5 : b <= 4 ? 1 : b <= 7 ? 2 : b <= 9 ? 3 : b <= 14 ? 4 : 5; }

/* "41% · 1,8 GB / 4,4 GB · 22,4 MB/s · 1m 56s" from a job snapshot; the list
   only carries the percentage, so the first paint may have only that. */
function progressText(p, pct) {
  if (!p || !p.bytes_total) { return pct ? pct + "%" : t("downloading"); }
  return Math.round(p.bytes_done / p.bytes_total * 100) + "% · " + fmtBytes(p.bytes_done) + " / " + fmtBytes(p.bytes_total) +
    (p.speed_bps ? " · " + fmtBytes(p.speed_bps) + "/s" : "") + (p.eta_secs ? " · " + fmtEta(p.eta_secs) : "");
}

/* Recommended, this card and what is missing (or the comfortable size). */
function reqCells(m, hw) {
  var need = Number(m.min_vram_gb) || 0, cuda = !!(hw.cuda_usable && hw.vram_gb > 0);
  var have = cuda ? Number(hw.vram_gb) : Number(hw.ram_gb) || 0;
  var here = cuda ? tr("ESTA PLACA", "THIS CARD") : tr("ESTE COMPUTADOR", "THIS COMPUTER");
  function c(k, v, cls) { return '<div class="' + (cls || "") + '"><span>' + esc(k) + '</span><b>' + esc(v) + '</b></div>'; }
  if (m.server_only || !need) { return c(tr("ONDE RODA", "WHERE IT RUNS"), tr("Só em servidor", "Servers only"), "mu") + c(here, gbs(have)) + c("—", "—", "mu"); }
  var gap = need - have;
  return c(tr("RECOMENDADO", "RECOMMENDED"), gbs(need)) + c(here, gbs(have)) +
    (gap > 0 ? c(tr("FALTAM", "SHORT BY"), gbs(gap), "gap") : c(tr("IDEAL", "IDEAL"), gbs(Math.ceil(need * 1.25)), "ideal"));
}

/* The second line of a row: the running download, or why the last one failed. */
function dlLine(m, job, failure) {
  if (job) {
    var pct = job.snap && job.snap.bytes_total ? Math.round(job.snap.bytes_done / job.snap.bytes_total * 100) : (Number(m.progress) || 0);
    return '<div class="gb-of-tr dl"><div class="gb-of-gt"></div><div class="gb-of-dlrow gb-dl-progress" id="gbJob_' + esc(job.id) + '" data-model-job="' + esc(job.id) + '" role="status">' +
      '<span class="gb-of-lab">' + esc(tr("BAIXANDO", "DOWNLOADING")) + '</span>' +
      '<div class="gb-of-bar gb-dl-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' + pct + '"><i data-w="' + pct + '"></i></div>' +
      '<span class="gb-dl-text">' + esc(progressText(job.snap, pct)) + '</span>' +
      '<button type="button" class="gb-of-btn sm dng" data-cancel="' + esc(job.id) + '">' + esc(t("cancel")) + '</button></div></div>';
  }
  if (!failure) { return ""; }
  var kept = Number(m.partial_bytes) > 0 ? " " + tr("%s já baixados ficam guardados: o download continua de onde parou.", "%s already downloaded are kept: the download continues where it stopped.").replace("%s", fmtBytes(m.partial_bytes)) : "";
  return '<div class="gb-of-tr dl fail"><div class="gb-of-gt"></div><div class="gb-of-dlrow" role="alert">' +
    '<span class="gb-of-dlwarn">' + ic(ICON.warn) + '</span><span class="gb-dl-text">' +
    esc(failText(failure).replace("%h", m.source_host || "huggingface.co") + kept) + '</span>' +
    '<button type="button" class="gb-of-btn sm" data-retry="' + esc(m.id) + '">' + ic(ICON.dl) + esc(tr("Tentar de novo", "Try again")) + '</button></div></div>';
}

/* ctx: { open, launch, recommended, failure, snap } */
function modelRow(m, lr, hw, ctx) {
  var downloading = m.status === "downloading" && m.job_id;
  var failedHere = lr && lr.last_failure && lr.last_failure.model === m.file;
  var size = fmtBytes(m.size_bytes);
  var a = aff(m, hw), open = ctx.open;
  var act;
  if (m.active) { act = '<span class="gb-of-btn sm inuse">' + ic(ICON.ok) + esc(tr("Em uso", "In use")) + '</span>'; }
  else if (downloading) { act = '<span class="gb-of-btn sm srv dlg">' + esc(tr("Baixando", "Downloading")) + '</span>'; }
  else if (m.downloaded) { act = '<button type="button" class="gb-of-btn sm" data-activate="' + esc(m.id) + '">' + ic(ICON.play) + esc(tr("Usar", "Use")) + '</button>'; }
  else if (m.server_only || !m.repo) { act = '<span class="gb-of-btn sm srv" tabindex="0" data-tip="' + esc(a.why) + '">' + esc(tr("Só servidor", "Server only")) + '</span>'; }
  else {
    var weak = !runsHere(m, hw);
    act = '<button type="button" class="gb-of-btn sm' + (weak ? ' weak' : '') + '" data-download="' + esc(m.id) + '" data-size="' + size + '" data-host="' + esc(m.source_host || "huggingface.co") + '"' +
      (weak ? ' data-tip="' + esc(tr("Não roda bem neste computador. ", "Does not run well on this computer. ") + a.why) + '"' : '') + '>' + ic(ICON.dl) + esc(t("install")) + '</button>';
  }
  var lvl = sizeLevel(m), segs = "";
  for (var i = 0; i < 5; i++) { segs += '<i class="' + (i < lvl ? "on" : "") + '"></i>'; }
  var meta = [m.licence ? t("licence") + " " + m.licence : "", m.source_host ? t("source") + " " + m.source_host : ""].filter(Boolean).join(" · ");
  var G = A._modelGarage;
  return '<div class="gb-of-m' + (open ? ' open' : '') + (downloading ? ' dl' : '') + '" data-row="' + esc(m.id) + '"><div class="gb-of-tr"><div class="gb-of-gt"></div><div class="gb-of-mn"><div><b>' + esc(m.name) + '</b><span>' + esc(m.quant || "") + '</span></div>' +
    (m.active || ctx.recommended ? '<div class="gb-of-tags">' + (m.active ? '<span class="gb-of-chip xs">' + esc(tr("EM USO", "IN USE")) + '</span>' : '') +
      (ctx.recommended ? '<span class="gb-of-chip xs line">' + esc(tr("RECOMENDADO AQUI", "RECOMMENDED HERE")) + '</span>' : '') + '</div>' : '') +
    (m.active && G ? G.placeLine(ctx.launch) : '') + '</div>' +
    '<div class="gb-of-box gb-of-3"><div><span class="gb-of-segs xs" data-tone="ink">' + segs + '</span><span class="t">' + esc(tr(WORDS[lvl][0], WORDS[lvl][1]) + (m.params ? " · " + m.params : "")) + '</span></div>' +
    '<div class="gb-of-aff" data-tone="' + a.tone + '" tabindex="0" data-tip="' + esc(a.why) + '"><div><b>' + (a.tone === "none" ? "—" : a.pct + "%") + '</b><span class="t">' + esc(a.label) + '</span></div>' +
    '<div class="gb-of-bar"><i data-w="' + (a.tone === "none" ? 0 : a.pct) + '"></i></div></div><span class="dl">' + esc(size) + '</span></div>' +
    '<div class="gb-of-act">' + act + '</div><button type="button" class="gb-of-chev" data-open="' + esc(m.id) + '" aria-expanded="' + open + '" title="' + esc(tr("Detalhes", "Details")) + '">' +
    (G ? G.svg("m6 9 6 6 6-6", 14, 3) : "") + '</button></div>' +
    '<div class="gb-of-tr x"' + (open ? '' : ' hidden') + '><div class="gb-of-gt"></div><div class="gb-of-mx"><div class="gb-of-row">' + capsChips(m) + '</div>' +
    (meta ? '<span class="m2">' + esc(meta) + '</span>' : '') +
    (failedHere ? '<p class="gb-set-warn">' + esc(S().errText(lr.last_failure.code)) + '</p>' : '') +
    (m.downloaded && !m.active ? '<div><button type="button" class="gb-of-btn sm dng" data-delete="' + esc(m.id) + '">' + esc(t("remove")) + '</button></div>' : '') +
    '</div><div class="gb-of-req gb-of-3">' + reqCells(m, hw) + '</div></div>' +
    dlLine(m, downloading ? { id: m.job_id, snap: ctx.snap } : null, !downloading && !m.downloaded ? ctx.failure : null) + '</div>';
}

/* Widths from data-w (0-100), set through the style object, which the policy allows. */
function applyWidths(root) {
  (root || document).querySelectorAll("[data-w]").forEach(function (i) {
    i.style.width = Math.max(0, Math.min(100, Number(i.getAttribute("data-w")) || 0)) + "%";
  });
}

A._modelRows = { modelRow: modelRow, progressText: progressText, applyWidths: applyWidths, runsHere: runsHere, aff: aff };
})();
