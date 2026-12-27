"use strict";

// #4748 — brief-driven studio: song / instrumental / vocal variation creation,
// stored track library and audio export. Generation runs through the existing
// /api/jukebox/generate + /api/jukebox/jobs endpoints; nothing is simulated.
(function (window) {
  if (window.GBJukeboxStudio) return;

  function create(deps) {
    var root = deps.root;
    var state = deps.state;
    var t = deps.t;
    var apiFetch = deps.apiFetch;
    var apiUrl = deps.apiUrl;
    var audioBlob = deps.audioBlob;
    var trackFromResult = deps.trackFromResult;
    var showMessage = deps.showMessage;
    var setStatus = deps.setStatus;
    var setControls = deps.setControls;
    var renderQueue = deps.renderQueue;
    var helpers = deps.helpers || window.GBJukeboxHelpers || {};
    var escapeHtml = helpers.escapeHtml || function (value) { return String(value == null ? "" : value); };
    var getPlayback = typeof deps.getPlayback === "function" ? deps.getPlayback : function () { return deps.playback; };
    var requestScope = helpers.createRequestScope ? helpers.createRequestScope() : { make: function () { return { signal: undefined, abort: function () {} }; }, drop: function () {}, abortAll: function () {} };
    var disposed = false;
    var busy = false;
    var jobSeq = 0;
    var activeJob = null;
    var library = helpers.loadLibrary ? helpers.loadLibrary() : [];

    var form = document.getElementById("jukeboxBriefForm");
    var briefInput = document.getElementById("jukeboxBrief");
    var modeSelect = document.getElementById("jukeboxMode");
    var lyricsField = document.getElementById("jukeboxLyricsField");
    var lyricsInput = document.getElementById("jukeboxLyrics");
    var sourceField = document.getElementById("jukeboxSourceField");
    var sourceSelect = document.getElementById("jukeboxSource");
    var durationInput = document.getElementById("jukeboxDuration");
    var generateButton = document.getElementById("jukeboxGenerate");
    var createStatus = document.getElementById("jukeboxCreateStatus");
    var libraryList = document.getElementById("jukeboxLibrary");
    var libraryCount = document.getElementById("jukeboxLibraryCount");
    var libraryEmpty = document.getElementById("jukeboxLibraryEmpty");
    var storeButton = document.getElementById("jukeboxStore");
    var exportButton = document.getElementById("jukeboxExport");
    var varyButton = document.getElementById("jukeboxVary");

    function setCreateStatus(message) {
      if (!createStatus) return;
      createStatus.textContent = message || "";
    }

    function modeKey(mode) {
      if (mode === "song") return "song";
      if (mode === "vocal_variation") return "vocal-variation";
      return "instrumental";
    }

    function modeLabel(mode) {
      var key = modeKey(mode);
      var fallback = key === "song" ? "Song" : key === "vocal-variation" ? "Vocal variation" : "Instrumental";
      return t("jukebox-mode-" + key, fallback);
    }

    function findLibrary(id) {
      for (var i = 0; i < library.length; i += 1) if (library[i].id === String(id)) return library[i];
      return null;
    }

    function findSource(id) {
      if (!id) return null;
      if (state.current && (state.current.id === id || state.current.path === id)) return state.current;
      return findLibrary(id);
    }

    function renderLibrary() {
      if (!libraryList) return;
      if (libraryCount) libraryCount.textContent = t("jukebox-library-count", "{count} STORED", { count: library.length });
      if (libraryEmpty) libraryEmpty.hidden = library.length > 0;
      if (!library.length) { libraryList.innerHTML = ""; return; }
      libraryList.innerHTML = library.slice(0, 30).map(function (entry, index) {
        var number = String(index + 1).padStart(2, "0");
        var detail = modeLabel(entry.mode);
        if (entry.fixture) detail += " · " + t("jukebox-fixture-instrumental", "LOCAL FIXTURE");
        if (entry.meta && entry.meta.line) detail += " · " + entry.meta.line;
        var id = escapeHtml(entry.id);
        return '<li data-library-id="' + id + '">' +
          '<i class="jukebox-vinyl" aria-hidden="true"><b>' + number + '</b></i>' +
          '<div class="jukebox-library-info"><strong title="' + escapeHtml(entry.title) + '">' + escapeHtml(entry.title) + '</strong>' +
          '<span title="' + escapeHtml(detail) + '">' + escapeHtml(detail) + '</span></div>' +
          '<div class="jukebox-library-actions" role="group" aria-label="' + escapeHtml(t("jukebox-queue-actions", "Track actions")) + '">' +
          '<button type="button" class="track-action" data-library-action="play" data-library-id="' + id + '" data-i18n-aria-label="jukebox-library-play-label" aria-label="' + escapeHtml(t("jukebox-library-play-label", "Play this stored track")) + '">' + escapeHtml(t("jukebox-library-play", "Play")) + '</button>' +
          '<button type="button" class="track-action" data-library-action="export" data-library-id="' + id + '" data-i18n-aria-label="jukebox-library-export-label" aria-label="' + escapeHtml(t("jukebox-library-export-label", "Export this stored track")) + '">' + escapeHtml(t("jukebox-export", "EXPORT")) + '</button>' +
          '<button type="button" class="track-action" data-library-action="remove" data-library-id="' + id + '" data-i18n-aria-label="jukebox-library-remove-label" aria-label="' + escapeHtml(t("jukebox-library-remove-label", "Remove this stored track from the library")) + '">' + escapeHtml(t("jukebox-library-remove", "Remove")) + '</button>' +
          '</div></li>';
      }).join("");
    }

    function refreshSources() {
      if (!sourceSelect) return;
      var selected = sourceSelect.value;
      var seen = Object.create(null);
      var items = [{ id: "", label: t("jukebox-source-none", "No track selected") }];
      function add(track) {
        if (!track || !track.path) return;
        var id = String(track.id || track.path);
        if (seen[id]) return;
        seen[id] = true;
        items.push({ id: id, label: String(track.title || id) });
      }
      add(state.current);
      library.forEach(add);
      sourceSelect.innerHTML = items.map(function (item) {
        return '<option value="' + escapeHtml(item.id) + '">' + escapeHtml(item.label) + '</option>';
      }).join("");
      if (selected && seen[selected]) sourceSelect.value = selected;
      else if (state.current && state.current.id && seen[String(state.current.id)]) sourceSelect.value = String(state.current.id);
      else sourceSelect.value = "";
    }

    function updateModeFields() {
      var mode = modeSelect ? modeSelect.value : "song";
      var instrumental = mode === "instrumental";
      if (lyricsInput) lyricsInput.disabled = instrumental;
      if (lyricsField) lyricsField.hidden = instrumental;
      if (sourceField) sourceField.hidden = mode !== "vocal_variation";
      if (mode === "vocal_variation" && sourceSelect && !sourceSelect.value && state.current) {
        var currentId = String(state.current.id || "");
        var hasOption = false;
        for (var i = 0; i < sourceSelect.options.length; i += 1) {
          if (sourceSelect.options[i].value === currentId) { hasOption = true; break; }
        }
        if (currentId && hasOption) sourceSelect.value = currentId;
      }
      refreshControls();
    }

    function setBusy(value) {
      busy = !!value;
      if (generateButton) {
        generateButton.disabled = busy;
        generateButton.textContent = busy ? t("jukebox-generating", "WORKING…") : t("jukebox-generate", "GENERATE");
      }
      refreshControls();
    }

    function refreshControls() {
      var current = state.current;
      var stored = !!(current && helpers.isTrackStored && helpers.isTrackStored(current));
      refreshSources();
      var sourceReady = !!findSource(sourceSelect ? sourceSelect.value : "");
      if (storeButton) {
        storeButton.disabled = busy || !current || stored;
        storeButton.textContent = stored ? t("jukebox-stored", "STORED") : t("jukebox-store", "STORE");
        storeButton.setAttribute("aria-pressed", String(stored));
      }
      if (exportButton) exportButton.disabled = busy || !current;
      if (varyButton) varyButton.disabled = busy || (!current && !library.length && !sourceReady);
    }

    function collectPayload() {
      var mode = modeSelect ? modeSelect.value : "song";
      var brief = briefInput ? briefInput.value : "";
      var lyrics = lyricsInput ? lyricsInput.value : "";
      var duration = durationInput ? durationInput.value : "60";
      if (mode === "vocal_variation") {
        var source = findSource(sourceSelect ? sourceSelect.value : "");
        if (!source) return { error: t("jukebox-source-required", "Choose a source track for the vocal variation.") };
        if (helpers.buildVariationPayload) {
          return { payload: helpers.buildVariationPayload(source, { brief: brief, lyrics: lyrics, duration: duration }) };
        }
        return { payload: { mode: "vocal_variation", brief: brief, lyrics: lyrics, vocal_style: "expressive lead vocal", instrumental: false, vocals: true, variation_of: source.id || source.path, source_track_id: source.id || source.path, duration: helpers.normalizeDuration ? helpers.normalizeDuration(duration) : 60 } };
      }
      var payload = helpers.buildBriefPayload
        ? helpers.buildBriefPayload(brief, mode, { lyrics: lyrics, duration: duration })
        : { brief: brief, description: brief, prompt: brief, lyrics: mode === "instrumental" ? "" : lyrics, mode: mode, instrumental: mode === "instrumental", vocals: mode !== "instrumental", duration: helpers.normalizeDuration ? helpers.normalizeDuration(duration) : 60 };
      if (!payload.brief) return { error: t("jukebox-brief-required", "Describe the song before generating.") };
      return { payload: payload };
    }

    function failJob(error) {
      activeJob = null;
      setBusy(false);
      var message = (error && error.message) || t("jukebox-generation-failed", "Could not create the track. Check the engine and try again.");
      showMessage(message);
      setCreateStatus(message);
      if (!state.current) setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"), message);
      refreshControls();
    }

    async function pollJob() {
      if (disposed || !activeJob || !activeJob.jobId || activeJob.inFlight) return;
      var job = activeJob;
      var seq = job.seq;
      var request = requestScope.make();
      job.inFlight = true;
      job.request = request;
      try {
        var result = await apiFetch(apiUrl("/api/jukebox/jobs/" + encodeURIComponent(job.jobId)), { signal: request.signal });
        if (disposed || !activeJob || activeJob.seq !== seq) return;
        if (result.status === "failed") throw new Error(result.error || t("jukebox-generation-failed", "Could not create the track. Check the engine and try again."));
        if (result.status !== "succeeded") { setCreateStatus(t("jukebox-rendering", "RENDERING")); return; }
        var tracks = result.tracks || [];
        if (!tracks.length) throw new Error(t("jukebox-no-track", "The engine returned no track. Press retry."));
        var track = trackFromResult(tracks[0], job.pending, 0);
        activeJob = null;
        setBusy(false);
        library = (helpers.storeTrack ? helpers.storeTrack(track) : library) || library;
        renderLibrary();
        setCreateStatus(t("jukebox-track-stored", "Saved to library"));
        showMessage("");
        var engine = getPlayback();
        if (engine && typeof engine.playTrackNow === "function") await engine.playTrackNow(track);
        refreshControls();
      } catch (error) {
        if (disposed || (error && error.name === "AbortError")) return;
        if (!activeJob || activeJob.seq !== seq) return;
        failJob(error);
      } finally {
        job.inFlight = false;
        if (job.request === request) job.request = null;
        requestScope.drop(request);
      }
    }

    async function startJob(payload) {
      if (disposed || busy) return false;
      setBusy(true);
      showMessage("");
      if (!state.current) setStatus(t("jukebox-composing", "COMPOSING…"), t("jukebox-composing-detail", "RENDERING THE REQUESTED TRACK"));
      setCreateStatus(t("jukebox-composing", "COMPOSING…"));
      var seq = (jobSeq += 1);
      var job = { seq: seq, jobId: null, inFlight: false, request: null, payload: payload, pending: null };
      activeJob = job;
      var request = requestScope.make();
      job.request = request;
      try {
        var created = await apiFetch(apiUrl("/api/jukebox/generate"), { method: "POST", body: JSON.stringify(payload), signal: request.signal });
        if (disposed || !activeJob || activeJob.seq !== seq) return false;
        job.jobId = created.job_id;
        job.pending = {
          id: "studio-" + String(created.job_id || seq),
          title: payload.title || t("jukebox-song", "Song"),
          genre: state.genre,
          mode: payload.mode,
          instrumental: payload.instrumental === true,
          brief: payload.brief,
          lyrics: payload.lyrics,
          vocalStyle: payload.vocal_style,
          variationOf: payload.variation_of
        };
        setCreateStatus(t("jukebox-queued", "QUEUED"));
        await pollJob();
        return true;
      } catch (error) {
        if (disposed || (error && error.name === "AbortError")) return false;
        if (!activeJob || activeJob.seq !== seq) return false;
        failJob(error);
        return false;
      } finally {
        if (job.request === request) job.request = null;
        requestScope.drop(request);
      }
    }

    async function submitGeneration(event) {
      if (event && event.preventDefault) event.preventDefault();
      if (disposed || busy) return false;
      var built = collectPayload();
      if (built.error) { showMessage(built.error); setCreateStatus(built.error); return false; }
      return startJob(built.payload);
    }

    async function createVariation() {
      if (disposed || busy) return false;
      var source = state.current || library[0];
      if (!source) {
        var message = t("jukebox-source-required", "Choose a source track for the vocal variation.");
        showMessage(message);
        setCreateStatus(message);
        return false;
      }
      if (modeSelect) modeSelect.value = "vocal_variation";
      updateModeFields();
      var brief = briefInput ? briefInput.value : "";
      var lyrics = lyricsInput ? lyricsInput.value : "";
      var duration = durationInput ? durationInput.value : "60";
      var payload = helpers.buildVariationPayload
        ? helpers.buildVariationPayload(source, { brief: brief, lyrics: lyrics, duration: duration })
        : { mode: "vocal_variation", brief: brief || ("Vocal variation of " + (source.title || "the selected track")), lyrics: lyrics, instrumental: false, vocals: true, variation_of: source.id || source.path, source_track_id: source.id || source.path, duration: helpers.normalizeDuration ? helpers.normalizeDuration(duration) : 60 };
      return startJob(payload);
    }

    function storeCurrent() {
      if (disposed || !state.current || !helpers.storeTrack) return false;
      library = helpers.storeTrack(state.current) || library;
      renderLibrary();
      setCreateStatus(t("jukebox-track-stored", "Saved to library"));
      showMessage("");
      refreshControls();
      return true;
    }

    async function exportTrack(track) {
      if (disposed || !track || !track.path) return false;
      setCreateStatus(t("jukebox-exporting", "EXPORTING…"));
      try {
        var blob = await audioBlob(track.path);
        var objectUrl = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = objectUrl;
        link.download = helpers.exportFilename ? helpers.exportFilename(track) : ((track.title || "jukebox-track") + ".wav");
        link.rel = "noopener";
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(objectUrl); }, 1000);
        setCreateStatus(t("jukebox-export-started", "Export started"));
        showMessage("");
        return true;
      } catch (error) {
        if (error && error.name === "AbortError") return false;
        var message = t("jukebox-export-failed", "Could not export the track.");
        showMessage(message);
        setCreateStatus(message);
        return false;
      }
    }

    function exportCurrent() {
      if (!state.current) return false;
      return exportTrack(state.current);
    }

    function clearSession() {
      if (activeJob && activeJob.request) {
        try { activeJob.request.abort(); } catch (error) { /* already aborted */ }
      }
      activeJob = null;
      requestScope.abortAll();
      setBusy(false);
      setCreateStatus("");
    }

    function handleLibraryClick(event) {
      if (disposed) return;
      var button = event.target.closest ? event.target.closest("[data-library-action]") : null;
      if (!button || !root.contains(button)) return;
      event.preventDefault();
      var id = button.getAttribute("data-library-id");
      var action = button.getAttribute("data-library-action");
      var entry = findLibrary(id);
      if (!entry) return;
      if (action === "play") {
        var engine = getPlayback();
        if (engine && typeof engine.playTrackNow === "function") engine.playTrackNow(entry);
      } else if (action === "export") {
        exportTrack(entry);
      } else if (action === "remove") {
        library = helpers.removeLibraryTrack ? helpers.removeLibraryTrack(id) : library.filter(function (item) { return item.id !== String(id); });
        renderLibrary();
        refreshControls();
      }
    }

    if (form) form.addEventListener("submit", submitGeneration);
    if (modeSelect) modeSelect.addEventListener("change", updateModeFields);
    if (storeButton) storeButton.addEventListener("click", function (event) { event.preventDefault(); storeCurrent(); });
    if (exportButton) exportButton.addEventListener("click", function (event) { event.preventDefault(); exportCurrent(); });
    if (varyButton) varyButton.addEventListener("click", function (event) { event.preventDefault(); createVariation(); });
    root.addEventListener("click", handleLibraryClick);

    updateModeFields();
    renderLibrary();
    refreshControls();

    return {
      startJob: startJob,
      pollJob: pollJob,
      submitGeneration: submitGeneration,
      createVariation: createVariation,
      storeCurrent: storeCurrent,
      exportCurrent: exportCurrent,
      exportTrack: exportTrack,
      renderLibrary: renderLibrary,
      refreshControls: refreshControls,
      updateModeFields: updateModeFields,
      clearSession: clearSession,
      dispose: function () { if (!disposed) { disposed = true; clearSession(); } }
    };
  }

  window.GBJukeboxStudio = { create: create };
})(window);
