"use strict";

// #3520 — the JukeBox radio engine: render queue, load a track, play it and
// keep the station state truthful when a request fails. UI-only module: it
// receives the DOM actions from jukebox.js so both files stay small.
(function (window) {
  if (window.GBJukeboxPlayback) return;

  function create(deps) {
    var state = deps.state;
    var audio = deps.audio;
    var GENRES = deps.GENRES;
    var BUFFER_TARGET = deps.BUFFER_TARGET;
    var t = deps.t;
    var apiFetch = deps.apiFetch;
    var audioBlob = deps.audioBlob;
    var buildPayload = deps.buildPayload;
    var trackFromResult = deps.trackFromResult;
    var trackDetail = deps.trackDetail;
    var setStatus = deps.setStatus;
    var setBuffer = deps.setBuffer;
    var renderQueue = deps.renderQueue;
    var setControls = deps.setControls;
    var showMessage = deps.showMessage;
    var updateGenreDisplay = deps.updateGenreDisplay;
    var saveGenre = deps.saveGenre;
    var closeGenreMenu = deps.closeGenreMenu;

    async function generateNext() {
      if (state.replay || state.pending || state.queue.length >= BUFFER_TARGET) return;
      state.sequence += 1;
      var payload = buildPayload(GENRES[state.genre], state.sequence);
      var requestedGenre = state.genre;
      var token = state.token;
      state.pending = {
        id: "pending-" + String(state.sequence),
        title: payload.title,
        genre: requestedGenre,
        status: "queued",
        job_id: null
      };
      setStatus("COMPOSING " + GENRES[requestedGenre].label.toUpperCase(),
        "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK");
      setBuffer(t("jukebox-buffering", "BUFFERING") + "…");
      renderQueue();
      setControls();
      try {
        var created = await apiFetch("/api/jukebox/generate", {
          method: "POST",
          body: JSON.stringify(payload)
        });
        if (!state.pending || state.pending.genre !== requestedGenre || token !== state.token) return;
        state.pending.job_id = created.job_id;
        state.pending.status = created.status || "queued";
        renderQueue();
      } catch (error) {
        if (token !== state.token) return;
        if (state.pending && state.pending.genre === requestedGenre) state.pending = null;
        state.retryGenre = requestedGenre;
        showMessage(error.message || "ACE-Step could not start this track.");
        setStatus("ENGINE UNAVAILABLE", "CHECK ACE-STEP AND PRESS RETRY");
        setBuffer("");
        renderQueue();
        setControls();
      }
    }

    async function pollPending() {
      var pending = state.pending;
      if (!pending || !pending.job_id) return;
      var token = state.token;
      try {
        var result = await apiFetch("/api/jukebox/jobs/" + encodeURIComponent(pending.job_id));
        if (state.pending !== pending || token !== state.token) return;
        pending.status = result.status;
        if (result.status === "failed") throw new Error(result.error || "Music generation failed");
        if (result.status !== "succeeded") { renderQueue(); return; }
        if (!(result.tracks || []).length) {
          throw new Error(t("jukebox-no-track", "The engine returned no track. Press retry."));
        }
        state.pending = null;
        if (pending.genre !== state.genre) return;
        (result.tracks || []).forEach(function (track, index) {
          state.queue.push(trackFromResult(track, pending, index));
        });
        renderQueue();
        if (state.stationActive && !state.current) await playNext();
        else if (state.stationActive) generateNext();
        setControls();
      } catch (error) {
        if (token !== state.token || state.pending !== pending) return;
        state.pending = null;
        state.retryGenre = pending.genre;
        showMessage(error.message || "ACE-Step could not finish this track.");
        setStatus("TRACK FAILED", "PRESS PLAY TO TRY ANOTHER INSTRUMENTAL");
        renderQueue();
        setControls();
      }
    }

    async function loadTrack(track, token) {
      state.current = track;
      setStatus(track.title.toUpperCase(), "LOADING GENERATED INSTRUMENTAL");
      setBuffer(t("jukebox-loading-track", "LOADING") + "…");
      renderQueue();
      setControls();
      var blob = await audioBlob(track.path);
      if (token !== state.token) return false;
      if (state.objectUrl) URL.revokeObjectURL(state.objectUrl);
      state.objectUrl = URL.createObjectURL(blob);
      audio.src = state.objectUrl;
      audio.load();
      var detail = "ACE-STEP INSTRUMENTAL • " + GENRES[track.genre].label.toUpperCase();
      var meta = trackDetail(track);
      if (meta) detail += " • " + meta;
      setStatus(track.title.toUpperCase(), detail);
      setBuffer("");
      state.retryGenre = null;
      setControls();
      return true;
    }

    async function playNextInternal(forceReady) {
      if (!state.stationActive) return;
      if (!forceReady && !state.primed && state.queue.length < BUFFER_TARGET) {
        setStatus("BUILDING PLAYLIST RESERVE",
          state.queue.length + " OF " + BUFFER_TARGET + " INSTRUMENTALS READY");
        await generateNext();
        return;
      }
      if (!state.primed) state.primed = true;
      if (!state.queue.length) {
        setStatus("BUFFERING STATION", "COMPOSING THE NEXT INSTRUMENTAL TRACK");
        await generateNext();
        return;
      }
      var token = state.token;
      var track = state.queue.shift();
      try {
        if (!await loadTrack(track, token)) return;
        generateNext();
        await audio.play();
        if (token !== state.token) {
          audio.pause();
          return;
        }
        showMessage("");
      } catch (error) {
        if (token !== state.token) {
          setControls();
          return;
        }
        if (error && error.name === "NotAllowedError") {
          setStatus(track.title.toUpperCase(), "TRACK READY • PRESS PLAY TO BEGIN");
        } else {
          showMessage(error.message || "Generated audio could not be played.");
          state.retryGenre = track.genre || state.genre;
          state.current = null;
          setStatus("TRACK UNAVAILABLE", "PRESS RETRY TO REQUEST THE STATION AGAIN");
          setBuffer("");
          renderQueue();
        }
      }
      setControls();
    }

    function playNext(forceReady) {
      if (state.advancePromise) return state.advancePromise;
      var run = playNextInternal(!!forceReady);
      state.advancePromise = run;
      return run.finally(function () {
        if (state.advancePromise === run) state.advancePromise = null;
        setControls();
        renderQueue();
      });
    }

    function moveTrackNext(trackId) {
      var index = state.queue.findIndex(function (track) { return track.id === trackId; });
      if (index < 0) return false;
      if (index > 0) state.queue.unshift(state.queue.splice(index, 1)[0]);
      renderQueue();
      setControls();
      return true;
    }

    function removeTrack(trackId) {
      var index = state.queue.findIndex(function (track) { return track.id === trackId; });
      if (index < 0) return false;
      state.queue.splice(index, 1);
      renderQueue();
      setControls();
      return true;
    }

    async function playNextReady() {
      if (state.replay || !state.queue.length) {
        setControls();
        return;
      }
      state.stationActive = true;
      await playNext(true);
      updateGenreDisplay();
    }

    function queueTrackNext(trackId) {
      if (state.advancePromise) return false;
      return moveTrackNext(trackId);
    }

    async function startStation() {
      if (state.replay) return;
      if (!state.engineReady && !state.current) {
        state.retryGenre = state.genre;
        setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"),
          t("jukebox-engine-unavailable-detail", "Music generation is not configured. Press Retry when the engine is ready."));
        showMessage(t("jukebox-engine-unavailable-message", "The music engine is unavailable. Your station is preserved; retry when it is ready."));
        setControls();
        return;
      }
      showMessage("");
      state.stationActive = true;
      if (state.current && audio.src && !audio.ended) {
        if (audio.paused) {
          try { await audio.play(); }
          catch (error) { showMessage(error.message || "Playback could not start."); }
        }
        generateNext();
      } else {
        await playNext();
      }
      setControls();
      renderQueue();
      updateGenreDisplay();
    }

    async function togglePlayback() {
      if (state.replay) {
        if (!audio.paused && !audio.ended) audio.pause();
        else if (state.current) {
          if (audio.ended) audio.currentTime = 0;
          try { await audio.play(); }
          catch (error) { showMessage(t("jukebox-library-replay-failed", "Could not play this recording. Try again.")); }
        }
        setControls();
        return;
      }
      if (!state.stationActive) { await startStation(); return; }
      if (!audio.paused) { audio.pause(); return; }
      if (state.current && audio.src && !audio.ended) {
        try {
          await audio.play();
          showMessage("");
        } catch (error) {
          showMessage(error.message || "Playback could not resume.");
        }
        setControls();
        return;
      }
      await playNext();
    }

    function stopStation() {
      if (state.replay) {
        audio.pause();
        if (audio.currentTime) audio.currentTime = 0;
        setControls();
        return;
      }
      state.token += 1;
      state.pending = null;
      state.stationActive = false;
      state.retryGenre = null;
      audio.pause();
      if (audio.currentTime) audio.currentTime = 0;
      setBuffer("");
      if (state.current) {
        setStatus(state.current.title.toUpperCase(),
          t("jukebox-stopped-resume", "STOPPED · PRESS PLAY TO RESUME"));
      } else {
        setStatus("STATION STOPPED", "SELECT A GENRE OR PRESS PLAY");
      }
      setControls();
      renderQueue();
      updateGenreDisplay();
    }

    async function retryStation() {
      if (typeof deps.checkEngine === "function") await deps.checkEngine();
      if (state.replay) return;
      if (!state.engineReady && !state.current) {
        setControls();
        return;
      }
      var genre = state.retryGenre || state.highlighted || state.genre;
      if (!GENRES[genre]) genre = state.genre;
      state.retryGenre = null;
      state.token += 1;
      state.queue = [];
      state.pending = null;
      state.primed = false;
      state.genre = genre;
      state.highlighted = genre;
      saveGenre();
      showMessage("");
      setStatus(t("jukebox-retrying", "RETRYING {station} STATION",
        { station: GENRES[genre].label.toUpperCase() }), "");
      updateGenreDisplay();
      renderQueue();
      setControls();
      await startStation();
    }

    function clearCurrentAudio() {
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
      if (state.objectUrl) URL.revokeObjectURL(state.objectUrl);
      state.objectUrl = null;
      state.current = null;
    }

    var replay = window.GBJukeboxReplay
      ? window.GBJukeboxReplay.create(deps, clearCurrentAudio, startStation) : null;

    function dispose() {
      state.token += 1;
      state.pending = null;
      state.stationActive = false;
      if (state.replay && state.replay.station.url) URL.revokeObjectURL(state.replay.station.url);
      state.replay = null;
      clearCurrentAudio();
    }

    function activateGenre(value) {
      if (!GENRES[value]) { closeGenreMenu(true); return; }
      closeGenreMenu(true);
      if (state.replay) {
        if (value === state.genre) { replay.returnToStation(); return; }
        replay.restoreStation();
      }
      if (value === state.genre) {
        state.highlighted = value;
        updateGenreDisplay();
        if (!state.stationActive) startStation();
        return;
      }
      var wasActive = state.stationActive;
      state.token += 1;
      state.genre = value;
      state.highlighted = value;
      state.retryGenre = null;
      saveGenre();
      state.queue = [];
      state.pending = null;
      state.primed = false;
      clearCurrentAudio();
      showMessage("");
      updateGenreDisplay();
      renderQueue();
      setStatus(t("jukebox-tuning", "TUNING {station} STATION",
        { station: GENRES[value].label.toUpperCase() }),
      wasActive
        ? "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK"
        : t("jukebox-press-play-station", "PRESS PLAY TO START {station}",
          { station: GENRES[value].label.toUpperCase() }));
      state.stationActive = wasActive;
      if (wasActive) generateNext();
      setControls();
    }

    return {
      generateNext: generateNext,
      pollPending: pollPending,
      startStation: startStation,
      togglePlayback: togglePlayback,
      playNextReady: playNextReady,
      queueTrackNext: queueTrackNext,
      removeTrack: removeTrack,
      stopStation: stopStation,
      retryStation: retryStation,
      replayTrack: replay && replay.replayTrack,
      returnToStation: replay && replay.returnToStation,
      dispose: dispose,
      activateGenre: activateGenre
    };
  }

  window.GBJukeboxPlayback = { create: create };
})(window);
