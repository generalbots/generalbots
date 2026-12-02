"use strict";
/**
 * 10b_settings_model_local.js - Local model management for Settings > Modelo.
 * Split from 10_settings_model.js for the 450-line limit.
 * Uses A._modelShared (exposed by 10_settings_model.js) for shared state.
 *
 * Layout of the "Neste computador" detail: the engine first (state, install
 * with progress), then the installed models, then the ones that can be
 * installed. A download runs in its own row; nothing changes tab.
 */
(function () {
var A = window.GBAssistant;
function S() { return A._modelShared || {}; }
function esc(s){return String(s==null?"":s).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");}
function fmtBytes(b) { return b ? A.fmtBytes(b) : A.fmtBytes(0); }
function fmtEta(s){if(!s&&s!==0)return"";if(s<60)return s+"s";if(s<3600)return Math.floor(s/60)+"m "+(s%60)+"s";return Math.floor(s/3600)+"h "+Math.floor((s%3600)/60)+"m";}
function t(key) { return S().t ? S().t(key) : key; }
function tr(ptT, enT) { return A.locale && A.locale.startsWith("pt") ? ptT : enT; }
function shortName(m) { return typeof A.shortModelName === "function" ? A.shortModelName(m) : m; }

var jobPollers = {}, jobBusy = {};
/* Per model id: the last job snapshot of a running download, and the error of
   one that failed. The list loses a job when it ends, so the row's second
   line keeps these until the next download of that model. */
var dlSnap = {}, dlFail = {};

function renderLocalDetail(el) {
  el.innerHTML = '<div id="gbLocalContent"><p class="gb-set-busy">' +
    esc(A.t("assistant.connecting","Loading...")) + '</p></div>';
  loadLocalModels();
}

/* ---- Engine section ---- */
var ENGINE_FAIL = {
  engine_in_use: ["O motor em uso não pôde ser parado para a troca. Feche outros programas que usem o modelo local e tente de novo.", "The engine in use could not be stopped for the swap. Close other programs that use the local model and try again."],
  engine_download_failed: ["O download do motor novo falhou. O motor anterior continua instalado.", "The download of the new engine failed. The previous engine is still installed."],
  engine_new_failed: ["O motor novo não conseguiu iniciar o modelo que estava em uso. O motor anterior foi restaurado.", "The new engine could not start the model that was in use. The previous engine was restored."],
  engine_install_failed: ["O motor local não pôde ser instalado. Verifique a conexão com a internet e tente de novo.", "The local engine could not be installed. Check the internet connection and try again."]
};
function engineStageText(job) {
  if (!job || !job.update) return tr("Baixando e instalando o motor...", "Downloading and installing the engine...");
  if (job.stage === "stopping") return tr("Parando o motor em uso...", "Stopping the engine in use...");
  if (job.stage === "starting") return tr("Iniciando o modelo com o motor novo...", "Starting the model with the new engine...");
  return tr("Baixando o motor novo...", "Downloading the new engine...");
}
/* The server picks the engine build for this machine (botcorepkg llama.rs) and
   sizes its download (engine_update::download_bytes): a CUDA build brings
   NVIDIA's runtime libraries, over 600 MB; the processor build is under 100 MB.
   The NVIDIA licence notice is only due when that download happens. */
var CUDA_BUILD_BYTES = 300000000;
function cudaDownload(lr) { var i = (lr && lr.install_info) || {}; return Number(i.download_size_bytes) > CUDA_BUILD_BYTES; }
var engineDone = "";  /* job id of an install that ended while this page watched it */
var revealEngine = false;  /* the redraw after it shrinks the page: bring the result back into view */
function enginePct(job) { return job && job.bytes_total ? Math.round(job.bytes_done / job.bytes_total * 100) : -1; }
function engineFailText(job) { var p = ENGINE_FAIL[job.code] || ["A instalação do motor falhou.", "The engine install failed."]; return tr(p[0], p[1]); }

function engineSection(lr) {
  lr = lr || {};
  var job = lr.install_job;
  var installing = lr.installing && job;
  var info = lr.install_info || {};
  var size = fmtBytes(info.download_size_bytes), host = info.download_host || "github.com";
  var state, body = "", EG = A._engineGpu, cpuOnly = !!(EG && EG.cpuOnly(lr));
  var gpuHtml = EG && lr.installed && !installing ? EG.engineHtml(lr, size, host) : "";  /* 10o: is the card used? */
  if (installing) {
    state = job.update ? tr("Atualizando", "Updating") : tr("Instalando", "Installing");
    var pct = enginePct(job);
    body = '<div class="gb-of-dlp gb-dl-progress" id="gbEngineJob" data-job="' + esc(job.job_id) + '" role="status">' +
      '<div class="gb-of-bar' + (pct < 0 ? ' gb-of-wait"><i></i>' : ' gb-dl-bar"><i data-w="' + pct + '"></i>') + '</div>' +
      '<span class="gb-dl-text">' + esc(engineStageText(job)) + '</span></div>';
  } else if (!lr.installed) {
    state = tr("Não instalado", "Not installed");
    body = '<p class="gb-of-hint">' + esc(tr(
        "Necessário para usar modelos neste computador. Download de cerca de %s de %h.",
        "Needed to run models on this computer. A download of about %s from %h.")
        .replace("%s", size).replace("%h", host)) + '</p>' +
      '<div class="gb-of-row"><button class="gb-of-btn pri" id="gbInstallRuntime">' +
      esc(tr("Instalar o motor local", "Install the local engine")) + '</button></div>';
  } else if (job && job.state === "done" && engineDone === job.job_id && !lr.update_available) {
    state = job.update ? tr("Atualizado", "Updated") : tr("Instalado", "Installed");
    body = '<p class="gb-of-done" role="status">' + (A._modelGarage ? A._modelGarage.svg("M20 6 9 17l-5-5", 15, 2.4) : "") + '<span><b>' +
      esc(job.update ? tr("Motor local atualizado", "Local engine updated") : tr("Motor local instalado", "Local engine installed")) + '</b>' +
      esc(lr.build ? " · " + tr("versão %n", "version %n").replace("%n", lr.build) : "") + '<br>' +
      esc(tr("Agora escolha um modelo na lista abaixo: instale um ou use um já baixado.",
        "Now choose a model in the list below: install one or use one already downloaded.")) + '</span></p>';
  } else {
    if (lr.running && lr.loaded_model) {
      state = tr("Em execução", "Running");
      body = '<p class="gb-of-hint">' + esc(tr("Modelo carregado: %m", "Model loaded: %m").replace("%m", shortName(lr.loaded_model))) + '</p>';
    } else {
      state = tr("Instalado, parado", "Installed, stopped");
      body = '<p class="gb-of-hint">' + esc(tr(
        "Inicia quando você escolhe um modelo deste computador.",
        "Starts when you choose a model on this computer.")) + '</p>';
    }
    if (lr.update_available && !cpuOnly) {
      body += '<p class="gb-of-hint">' + esc(lr.engine_damaged ? tr("Os arquivos do motor mudaram desde a instalação. Reinstale-o para usar modelos locais.", "The engine files changed since the install. Reinstall it to use local models.") : tr(
          "Há uma versão mais nova do motor (%n). Modelos recentes, como o Qwen3.5, só abrem com ela. Download de cerca de %s de %h.",
          "A newer version of the engine is available (%n). Recent models, such as Qwen3.5, only open with it. A download of about %s from %h.")
          .replace("%n", lr.available_build || "").replace("%s", size).replace("%h", host)) + '</p>' +
        '<div class="gb-of-row"><button class="gb-of-btn pri" id="gbInstallRuntime" data-update="1"' +
        ' data-size="' + esc(size) + '" data-host="' + esc(host) + '">' +
        esc(lr.engine_damaged ? tr("Reinstalar o motor local", "Reinstall the local engine") : tr("Atualizar o motor local", "Update the local engine")) + '</button></div>';
    } else if (lr.build) {
      body += '<p class="gb-of-hint">' + esc(tr("Versão do motor: %n", "Engine version: %n").replace("%n", lr.build)) + '</p>';
    }
  }
  body += gpuHtml;
  if (!installing && job && job.state === "failed") {
    body += '<p class="gb-set-warn">' + esc(engineFailText(job)) + '</p>';
  }
  var done = !!(job && job.state === "done" && engineDone === job.job_id);
  return { state: state, body: body, quiet: !installing && lr.installed && !lr.update_available && !gpuHtml && !done && !(job && job.state === "failed") };
}
/* The engine is only shown while it needs the person: not installed, an
   update, an install running, one that failed, or one that just ended here
   (installed, with its version). Otherwise its build is in the head. */
function engineNotice(lr) {
  var e = engineSection(lr);
  if (e.quiet) { return ""; }
  return '<div class="gb-of-sec"><div class="gb-of-sec-h"><span class="gb-of-letter">' + "\u2699" + '</span><span class="gb-of-sec-t">' +
    esc(tr("Motor local", "Local engine")) + '</span><span class="gb-of-sp"></span><span class="gb-of-meta">' + esc(e.state.toUpperCase()) + '</span></div>' +
    '<div class="gb-of-sec-b gb-of-engine-b">' + e.body + '<div id="gbInstallMsg" class="gb-of-say"></div></div></div>';
}

function startEngineInstall() {
  S().setBusy(true, document.getElementById("gbInstallMsg"), tr("Iniciando...", "Starting..."));
  A.apiFetch("/api/llm/runtime/install", { method: "POST" }).then(function (r) {
    return r.json().catch(function () { return { error: "http_" + r.status }; });
  }).catch(function () { return { error: "unreachable" }; }).then(function (d) {
    S().setBusy(false);
    if (d && d.error) {
      var msg = document.getElementById("gbInstallMsg");
      if (msg) { msg.innerHTML = '<p class="gb-set-warn">' + esc(tr("A instalação não pôde começar.", "The install could not start.")) + ' (' + esc(d.error) + ')</p>'; }
      return;
    }
    S().refreshKeepingView();
  });
}

function bindEngine(container) {
  var btn = container.querySelector("#gbInstallRuntime");
  if (btn) { btn.addEventListener("click", function () {
    var hw = (S().localModels || {}).hardware || {}, rt = (S().cfg || {}).local_runtime || {};
    var cuda = !!(hw.cuda_usable && hw.vram_gb > 0) && cudaDownload(rt);
    var dlSize = fmtBytes(rt.install_info && rt.install_info.download_size_bytes);
    if (!btn.getAttribute("data-update")) {
      if (cuda) { S().inlineConfirm(A._freeDisclosure.cudaNoticeHtml(dlSize, rt.install_info && rt.install_info.download_host), startEngineInstall, true); }
      else { startEngineInstall(); }
      return;
    }
    var msg = tr("Baixar cerca de %s de %h e trocar o motor local? O modelo em uso fica parado durante a troca. Se o motor novo não funcionar, o anterior volta sozinho.",
        "Download about %s from %h and replace the local engine? The model in use stops during the swap. If the new engine does not work, the previous one comes back by itself.")
        .replace("%s", btn.getAttribute("data-size")).replace("%h", btn.getAttribute("data-host"));
    if (cuda) { S().inlineConfirm(esc(msg) + A._freeDisclosure.cudaNoticeHtml(dlSize, rt.install_info && rt.install_info.download_host), startEngineInstall, true); }
    else { S().inlineConfirm(msg, startEngineInstall); }
  }); }
  var jobEl = container.querySelector("#gbEngineJob");
  if (jobEl) { pollEngine(jobEl.getAttribute("data-job")); }
}

/* One poll of the engine job: its stage, the time it has run and, when the
   archive is downloaded, the bytes. At the end the detail is drawn again in
   the same view, and an install that ended shows that it did. */
async function engineTick(jobId) {
  var key = "engine:" + jobId;
  var el = document.getElementById("gbEngineJob");
  if (!el) { stopJobPoller(key); return; }
  if (jobBusy[key]) return;
  jobBusy[key] = true;
  try {
    var res = await A.fetchJSON("/api/llm/runtime/jobs/" + encodeURIComponent(jobId), null, 8000);
    var d = res.ok && res.data ? res.data : { state: "failed" };
    var txt = el.querySelector(".gb-dl-text"), pct = enginePct(d), bar = el.querySelector(".gb-of-bar");
    if (txt && d.state === "running") {
      txt.textContent = engineStageText(d) + " " + (pct >= 0 ? pct + "% · " + fmtBytes(d.bytes_done) + " / " + fmtBytes(d.bytes_total) + " · " : "") +
        fmtEta(Math.round((d.elapsed_ms || 0) / 1000));
    }
    if (bar && pct >= 0) { bar.classList.remove("gb-of-wait"); bar.firstChild.style.width = pct + "%"; }
    if (d.state !== "running") {
      stopJobPoller(key);
      if (d.state === "done") { engineDone = jobId; }
      revealEngine = true;
      S().refreshKeepingView();
      if (A._engineNow) { A._engineNow.refreshHosts(); }
    }
  } catch (e) { if (!e.timeout) stopJobPoller(key); }
  jobBusy[key] = false;
}
function pollEngine(jobId) {
  var key = "engine:" + jobId;
  if (jobPollers[key]) return;
  jobPollers[key] = setInterval(function () { engineTick(jobId); }, 2000);
}

/* ---- Model lists ---- */
async function loadLocalModels() {
  var container = document.getElementById("gbLocalContent");
  if (!container) return;
  var localModels;
  try {
    var r = await A.apiFetch("/api/llm/local/models");
    if (!r.ok) { container.innerHTML = '<p class="gb-set-hint">' + esc(t("noModels")) + '</p>'; return; }
    localModels = await r.json();
  } catch (e) { container.innerHTML = '<p class="gb-set-hint">' + esc(t("noModels")) + '</p>'; return; }
  S().localModels = localModels;
  var cfg = S().cfg;
  var lr = cfg && cfg.local_runtime;
  var hw = localModels.hardware || {};
  var all = [];
  (localModels.tiers || []).forEach(function (tier) { (tier.models || []).forEach(function (m) { all.push(m); }); });
  /* The model in use (or the first installed one) starts open, as in the reference. */
  if (openId === null) { openId = (all.filter(function (m) { return m.active; })[0] || all.filter(isInstalled)[0] || {}).id || ""; }
  var fit = all.filter(function (m) { return isInstalled(m) || runsHere(m, hw); });
  var shown = filter === "all" ? all : fit;
  var G = A._modelGarage;
  launch = G ? G.launchOf(localModels.last_launch, all.filter(function (m) { return m.active; })[0], lr) : null;
  var html = (A._modelMachine ? A._modelMachine.card(hw, localModels) : '') + engineNotice(lr) + (G ? G.placeNotice(launch) : '');
  html += '<div class="gb-of-sec" id="gbLocalModels"><div class="gb-of-sec-h"><span class="gb-of-letter">B</span><span class="gb-of-sec-t">' + esc(tr("Modelos locais", "Local models")) + '</span>' +
    '<span class="gb-of-sp"></span><div class="gb-of-seg" role="group">' + [["fit", tr("Cabem aqui", "Fit here"), fit.length], ["all", tr("Todos", "All"), all.length]].map(function (f) {
      return '<button type="button" data-filter="' + f[0] + '" aria-pressed="' + (filter === f[0]) + '">' + esc(f[1]) + '<span>' + f[2] + '</span></button>';
    }).join("") + '</div></div><div class="gb-of-tbl"><div><div class="gb-of-tr gb-of-th"><span></span><span>' + esc(tr("MODELO", "MODEL")) + '</span><div class="gb-of-3"><span>' +
    esc(tr("PORTE", "SIZE")) + '</span><span>' + esc(tr("AFINIDADE", "FIT")) + (A._modelGarage ? A._modelGarage.help(tr(
      "Quanto este computador aguenta o modelo. 100% roda com folga; abaixo de 60% não roda bem aqui. Passe o mouse no número para ver o motivo.",
      "How well this computer handles the model. 100% runs comfortably; under 60% it does not run well here. Hover the number to see why.")) : '') + '</span><span>' +
    esc(tr("TAMANHO", "DOWNLOAD")) + '</span></div><span></span><span></span></div>';
  [[tr("INSTALADOS", "INSTALLED"), shown.filter(isInstalled)], [tr("PARA INSTALAR", "TO INSTALL"), shown.filter(function (m) { return !isInstalled(m); })]].forEach(function (grp) {
    if (!grp[1].length) { return; }
    html += '<div class="gb-of-grp">' + esc(grp[0]) + ' · ' + grp[1].length + '</div>' + grp[1].map(function (m) { return modelRow(m, lr, hw); }).join("");
  });
  html += '</div></div></div><div id="gbLocalMsg" class="gb-of-say"></div>';
  container.innerHTML = html;
  A._modelRows.applyWidths(container);
  bindEngine(container);
  var engineBox = revealEngine && document.getElementById("gbInstallMsg");
  if (engineBox) {
    revealEngine = false;
    engineBox.parentNode.parentNode.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }
  bindModelActions(container);
  container.querySelectorAll("[data-filter]").forEach(function (b) {
    b.addEventListener("click", function () { filter = b.getAttribute("data-filter"); loadLocalModels(); });
  });
  var pick = container.querySelector("[data-pick-smaller]");
  if (pick) { pick.addEventListener("click", showSmaller); }
  var restart = container.querySelector("[data-restart-model]");
  if (restart) { restart.addEventListener("click", doRestartModel); }
  container.querySelectorAll("[data-open]").forEach(function (b) {
    b.addEventListener("click", function () {
      var id = b.getAttribute("data-open"), row = b.closest(".gb-of-m");
      openId = openId === id ? "" : id;
      container.querySelectorAll(".gb-of-m").forEach(function (r) {
        var on = r === row && openId === id;
        r.classList.toggle("open", on);
        r.querySelector("[data-open]").setAttribute("aria-expanded", String(on));
        r.querySelector(".gb-of-tr.x").hidden = !on;
      });
    });
  });
  container.querySelectorAll(".gb-dl-progress[data-model-job]").forEach(function (el) {
    startJobPoller(el.getAttribute("data-model-job"));
  });
}

var filter = "fit", openId = null, launch = null;
/* "Choose a smaller model": the list of the ones that fit, scrolled to and focused. */
async function showSmaller() {
  filter = "fit";
  await loadLocalModels();
  var sec = document.getElementById("gbLocalModels"), seg = sec && sec.querySelector('[data-filter="fit"]');
  if (!sec) { return; }
  sec.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  if (seg) { seg.focus({ preventScroll: true }); }
}
/* "Restart the model": POST /api/llm/local/restart, then re-fetch models. */
async function doRestartModel() {
  var box = document.querySelector(".gb-of-placen");
  var msg = document.getElementById("gbPlaceMsg");
  var btns = box ? box.querySelectorAll("button") : [];
  btns.forEach(function (b) { b.disabled = true; });
  if (msg) { msg.innerHTML = '<p class="gb-set-busy">' + esc(tr("Reiniciando o modelo… isso pode levar até um minuto.", "Restarting the model… this may take up to a minute.")) + '</p>'; }
  try {
    var r = await A.apiFetch("/api/llm/local/restart", { method: "POST" });
    if (r.status === 404) {
      if (A._modelGarage) { A._modelGarage.placeFallbackAdvice(box); }
      if (msg) { msg.innerHTML = ""; }
      return;
    }
    if (!r.ok) {
      var d = await r.json().catch(function () { return {}; });
      if (msg) { msg.innerHTML = '<p class="gb-set-warn">' + esc(tr("Não foi possível reiniciar o modelo.", "Could not restart the model.") + (d.error ? " (" + d.error + ")" : "")) + '</p>'; }
      btns.forEach(function (b) { b.disabled = false; });
      return;
    }
    await loadLocalModels();
  } catch (e) {
    if (msg) { msg.innerHTML = '<p class="gb-set-warn">' + esc(tr("Não foi possível reiniciar o modelo.", "Could not restart the model.")) + '</p>'; }
    btns.forEach(function (b) { b.disabled = false; });
  }
}
function isInstalled(m) { return !!(m.active || m.downloaded || m.status === "downloading"); }
function runsHere(m, hw) { return A._modelRows.runsHere(m, hw); }
function modelRow(m, lr, hw) {
  var models = S().localModels || {};
  return A._modelRows.modelRow(m, lr, hw, { open: openId === m.id, launch: launch, recommended: !m.server_only && models.recommended === m.id,
    failure: dlFail[m.id], snap: dlSnap[m.id] });
}

function bindModelActions(container) {
  container.querySelectorAll("[data-activate]").forEach(function(btn) {
    btn.addEventListener("click", function() { doActivate(btn.getAttribute("data-activate")); });
  });
  container.querySelectorAll("[data-delete]").forEach(function(btn) {
    btn.addEventListener("click", function() { doDelete(btn.getAttribute("data-delete")); });
  });
  container.querySelectorAll("[data-download]").forEach(function(btn) {
    btn.addEventListener("click", function() {
      var id = btn.getAttribute("data-download");
      S().inlineConfirm(t("confirmDl").replace("%s", btn.getAttribute("data-size")).replace("%h", btn.getAttribute("data-host")),
        function() { doDownload(id, btn); });
    });
  });
  container.querySelectorAll("[data-retry]").forEach(function(btn) {
    btn.addEventListener("click", function() { doDownload(btn.getAttribute("data-retry"), btn); });
  });
  container.querySelectorAll("[data-cancel]").forEach(function(btn) {
    btn.addEventListener("click", function() { doCancelJob(btn.getAttribute("data-cancel")); });
  });
}

async function doActivate(id) {
  var msg = document.getElementById("gbLocalMsg");
  var btn = document.querySelector('[data-activate="' + id + '"]');
  if (btn) { btn.disabled = true; }
  S().setBusy(true, msg, t("loadingLocal"));
  try {
    var r = await A.apiFetch("/api/llm/local/activate", { method: "POST", body: JSON.stringify({ model_id: id }) });
    var d = await r.json().catch(function () { return { error: "http_" + r.status }; });
    S().setBusy(false);
    if (!r.ok || d.error) {
      if (msg) msg.innerHTML = '<p class="gb-set-warn">' + esc(S().errText(d.error)) + '</p>';
      if (btn) { btn.disabled = false; }
      return;
    }
    if (d.restart_required && msg) {
      msg.innerHTML = '<p class="gb-set-hint">' + esc(t("restartNeeded")) + '</p>';
    }
    S().refreshAfterChange(true);
  } catch (e) {
    S().setBusy(false);
    if (msg) msg.innerHTML = '<p class="gb-set-warn">' + esc(S().errText("")) + '</p>';
    if (btn) { btn.disabled = false; }
  }
}

async function doDelete(id) {
  // Best-effort: a failed DELETE is reflected by the refreshed list below,
  // which re-reads authoritative server state; no toast needed here.
  try { await A.apiFetch("/api/llm/local/models/" + encodeURIComponent(id), { method: "DELETE" }); } catch (e) {}
  loadLocalModels();
}

async function doDownload(id, btn) {
  if (btn) { btn.disabled = true; }
  delete dlFail[id];
  delete dlSnap[id];
  var failure = "";
  try {
    var r = await A.apiFetch("/api/llm/local/models/" + encodeURIComponent(id) + "/download", { method: "POST" });
    var d = await r.json().catch(function () { return { error: "http_" + r.status }; });
    if (!r.ok || d.error) { failure = d.error || "http_" + r.status; }
  } catch (e) { failure = "unreachable"; }
  await loadLocalModels();
  if (failure) {
    var msg = document.getElementById("gbLocalMsg");
    if (msg) { msg.innerHTML = '<p class="gb-set-warn">' + esc(tr("O download não pôde começar.", "The download could not start.")) + ' (' + esc(failure) + ')</p>'; }
  }
}

async function doCancelJob(jobId) {
  // Best-effort: the poller and list refresh below converge on server state,
  // so a failed cancel request surfaces as the job still appearing in the list.
  try { await A.apiFetch("/api/llm/local/jobs/" + encodeURIComponent(jobId) + "/cancel", { method: "POST" }); } catch (e) {}
  stopJobPoller(jobId);
  loadLocalModels();
}

/* One poll of a model download (GET /api/llm/local/jobs/<id>): the row's
   second line follows it; at the end the list is read again, and a failure
   stays in that row with its reason. */
async function modelTick(jobId) {
  var el = document.getElementById("gbJob_" + jobId);
  if (!el) { stopJobPoller(jobId); return; }
  if (jobBusy[jobId]) return;
  jobBusy[jobId] = true;
  try {
    var res = await A.fetchJSON("/api/llm/local/jobs/" + encodeURIComponent(jobId), null, 8000);
    if (!res.ok || !res.data) { stopJobPoller(jobId); jobBusy[jobId] = false; return; }
    var d = res.data, id = d.model_id;
    if (id) { dlSnap[id] = d; }
    var txt = el.querySelector(".gb-dl-text");
    if (txt) { txt.textContent = A._modelRows.progressText(d); }
    var bar = el.querySelector(".gb-dl-bar > i");
    if (bar && d.bytes_total) {
      var pct = Math.round(d.bytes_done / d.bytes_total * 100);
      bar.style.width = pct + "%";
      bar.parentNode.setAttribute("aria-valuenow", String(pct));
    }
    if (d.state === "done" || d.state === "failed" || d.state === "cancelled") {
      stopJobPoller(jobId);
      if (id) { delete dlSnap[id]; }
      if (id && d.state === "failed") { dlFail[id] = d.error || "failed"; }
      loadLocalModels();
    }
  } catch (e) { if (!e.timeout) stopJobPoller(jobId); }
  jobBusy[jobId] = false;
}
function startJobPoller(jobId) {
  if (jobPollers[jobId]) return;
  jobPollers[jobId] = setInterval(function () { modelTick(jobId); }, 2000);
}

function stopJobPoller(jobId) {
  if (jobPollers[jobId]) { clearInterval(jobPollers[jobId]); delete jobPollers[jobId]; }
}

/* Expose to parent module */
A._modelLocal = {
  renderLocalDetail: renderLocalDetail,
  activate: function (id) { return doActivate(id); },
  startJobPoller: startJobPoller,
  stopJobPoller: stopJobPoller,
  /* One poll by hand, for the screenshot tool, which turns timers off. */
  tick: { model: modelTick, engine: engineTick }
};
})();
