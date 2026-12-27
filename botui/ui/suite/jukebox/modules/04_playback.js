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
    var apiUrl = typeof deps.apiUrl === "function" ? deps.apiUrl : function (url) { return url; };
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
    var disposed = false;
    var inFlight = Object.create(null);
    var requests = (deps.createRequestScope || window.GBJukeboxHelpers.createRequestScope)();

    function isCancelled(error, token) {
      return disposed || token !== state.token || !!(error && error.name === "AbortError");
    }

    function isAlive(token) {
      return !disposed && token === state.token;
    }

    function cancelFlights() {
      Object.keys(inFlight).forEach(function (key) {
        var flight = inFlight[key];
        delete inFlight[key];
        if (flight && flight.request) {
          requests.drop(flight.request);
          flight.request.abort();
        }
      });
    }

    async function generateNext() {
      if (disposed || state.pending || state.queue.length >= BUFFER_TARGET) return;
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
      if (!state.current) setStatus("COMPOSING " + GENRES[requestedGenre].label.toUpperCase(), "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK");
      setBuffer(t("jukebox-buffering", "BUFFERING") + "…");
      renderQueue();
      setControls();
      var request = requests.make();
      try {
        var created = await apiFetch(apiUrl("/api/jukebox/generate"), {
          method: "POST",
          body: JSON.stringify(payload),
          signal: request.signal
        });
        if (!isAlive(token) || !state.pending || state.pending.genre !== requestedGenre) return;
        state.pending.job_id = created.job_id;
        state.pending.status = created.status || "queued";
        renderQueue();
      } catch (error) {
        if (isCancelled(error, token)) return;
        if (state.pending && state.pending.genre === requestedGenre) state.pending = null;
        state.retryGenre = requestedGenre;
        showMessage(error.message || "ACE-Step could not start this track.");
        if (!state.current) setStatus("ENGINE UNAVAILABLE", "CHECK ACE-STEP AND PRESS RETRY");
        setBuffer("");
        renderQueue();
        setControls();
      } finally {
        requests.drop(request);
      }
    }

    async function pollPending() {
      if (disposed) return;
      var pending = state.pending;
      if (!pending || !pending.job_id) return;
      var jobKey = String(pending.job_id);
      if (inFlight[jobKey]) return;
      var token = state.token;
      var request = requests.make();
      var flight = { pending: pending, token: token, jobId: jobKey, request: request };
      inFlight[jobKey] = flight;
      try {
        var result = await apiFetch(apiUrl("/api/jukebox/jobs/" + encodeURIComponent(pending.job_id)), {
          signal: request.signal
        });
        if (disposed || inFlight[jobKey] !== flight) return;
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
        setBuffer("");
        renderQueue();
        if (inFlight[jobKey] === flight) delete inFlight[jobKey];
        requests.drop(request);
        if (state.stationActive && !state.current) await playNext();
        else if (state.stationActive) generateNext();
        if (!disposed) setControls();
      } catch (error) {
        if (disposed || (error && error.name === "AbortError") || inFlight[jobKey] !== flight) return;
        if (token !== state.token || state.pending !== pending) return;
        state.pending = null;
        state.retryGenre = pending.genre;
        showMessage(error.message || "ACE-Step could not finish this track.");
        if (!state.current) setStatus("TRACK FAILED", "PRESS PLAY TO TRY ANOTHER INSTRUMENTAL");
        setBuffer("");
        renderQueue();
        setControls();
      } finally {
        if (inFlight[jobKey] === flight) delete inFlight[jobKey];
        requests.drop(request);
      }
    }

    async function loadTrack(track, token) {
      if (!isAlive(token)) return false;
      if (!audio.paused) audio.pause();
      setStatus(track.title.toUpperCase(), "LOADING GENERATED INSTRUMENTAL");
      setBuffer(t("jukebox-loading-track", "LOADING") + "…");
      renderQueue();
      setControls();
      var request = requests.make();
      try {
        var blob = await audioBlob(track.path, { signal: request.signal, cancel: request });
        if (disposed) return false;
        if (token !== state.token) return false;
        if (state.objectUrl) URL.revokeObjectURL(state.objectUrl);
        state.objectUrl = URL.createObjectURL(blob);
        audio.src = state.objectUrl;
        audio.load();
        state.current = track;
        var genre = GENRES[track.genre] || GENRES[state.genre] || GENRES.ambient;
        var source = track.fixture ? t("jukebox-fixture-instrumental", "LOCAL FIXTURE") : "ACE-STEP INSTRUMENTAL";
        var detail = source + " • " + genre.label.toUpperCase();
        var meta = trackDetail(track);
        if (meta) detail += " • " + meta;
        setStatus(track.title.toUpperCase(), detail);
        setBuffer("");
        state.retryGenre = null;
        setControls();
        return true;
      } catch (error) {
        if (isCancelled(error, token)) return false;
        throw error;
      } finally {
        requests.drop(request);
      }
    }

    async function playNextInternal(forceReady) {
      if (disposed || !state.stationActive) return;
      if (!forceReady && !state.primed && state.queue.length < BUFFER_TARGET) {
        setStatus("BUILDING PLAYLIST RESERVE", state.queue.length + " OF " + BUFFER_TARGET + " INSTRUMENTALS READY");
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
        if (disposed || !isAlive(token)) return;
        generateNext();
        await audio.play();
        if (disposed) return;
        if (token !== state.token) {
          if (!state.stationActive) audio.pause();
          return;
        }
        showMessage("");
      } catch (error) {
        if (disposed) return;
        if (token !== state.token) {
          if (!state.stationActive) audio.pause();
          setControls();
          return;
        }
        if (error && error.name === "NotAllowedError") {
          setStatus(track.title.toUpperCase(), "TRACK READY • PRESS PLAY TO BEGIN");
        } else {
          showMessage(error.message || "Generated audio could not be played.");
          state.retryGenre = track.genre || state.genre;
          state.current = null;
          audio.pause();
          setStatus("TRACK UNAVAILABLE", "PRESS RETRY TO REQUEST THE STATION AGAIN");
          setBuffer("");
          renderQueue();
        }
      }
      setControls();
    }

    function playNext(forceReady) {
      if (disposed) return Promise.resolve();
      if (state.advancePromise) return state.advancePromise;
      var run = playNextInternal(!!forceReady);
      state.advancePromise = run;
      return run.finally(function () {
        if (state.advancePromise === run) state.advancePromise = null;
        if (disposed) return;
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
      if (disposed || state.retrying) return;
      if (!state.queue.length) {
        setControls();
        return;
      }
      state.stationActive = true;
      await playNext(true);
      if (disposed) return;
      updateGenreDisplay();
    }

    function queueTrackNext(trackId) {
      if (state.advancePromise || state.retrying) return false;
      return moveTrackNext(trackId);
    }

    async function startStation() {
      if (disposed) return;
      if (!state.engineReady && !state.current) {
        state.retryGenre = state.genre;
        setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"), t("jukebox-engine-unavailable-detail", "Music generation is not configured. Press Retry when the engine is ready."));
        showMessage(t("jukebox-engine-unavailable-message", "The music engine is unavailable. Your station is preserved; retry when it is ready."));
        setControls();
        return;
      }
      showMessage("");
      state.stationActive = true;
      if (state.current && audio.src && !audio.ended) {
        if (audio.paused) {
          try { await audio.play(); }
          catch (error) { if (!disposed) showMessage(error.message || "Playback could not start."); }
        }
        if (disposed) return;
        generateNext();
      } else {
        await playNext();
      }
      if (disposed) return;
      setControls();
      renderQueue();
      updateGenreDisplay();
    }

    async function togglePlayback() {
      if (disposed || state.retrying) return;
      if (!state.stationActive) { await startStation(); return; }
      if (!audio.paused) { audio.pause(); return; }
      if (state.current && audio.src && !audio.ended) {
        try {
          await audio.play();
          if (!disposed) showMessage("");
        } catch (error) {
          if (!disposed) showMessage(error.message || "Playback could not resume.");
        }
        if (disposed) return;
        setControls();
        return;
      }
      await playNext();
    }

    function stopStation() {
      if (disposed) return;
      state.token += 1;
      state.pending = null;
      cancelFlights();
      state.stationActive = false;
      state.retryGenre = null;
      audio.pause();
      if (audio.currentTime) audio.currentTime = 0;
      setBuffer("");
      if (state.current) {
        setStatus(state.current.title.toUpperCase(), t("jukebox-stopped-resume", "STOPPED · PRESS PLAY TO RESUME"));
      } else {
        setStatus("STATION STOPPED", "SELECT A GENRE OR PRESS PLAY");
      }
      setControls();
      renderQueue();
      updateGenreDisplay();
    }

    async function retryStation() {
      if (disposed) return;
      if (state.retrying) return;
      var owner = state.token;
      state.retrying = true;
      setControls();
      try {
        if (typeof deps.checkEngine === "function") await deps.checkEngine();
        if (disposed || owner !== state.token || (!state.engineReady && !state.current)) return;
        var genre = state.retryGenre || state.highlighted || state.genre;
        if (!GENRES[genre]) genre = state.genre;
        state.retryGenre = null;
        state.token += 1;
        state.queue = [];
        state.pending = null;
        cancelFlights();
        state.primed = false;
        state.genre = genre;
        state.highlighted = genre;
        saveGenre();
        if (!state.current) clearCurrentAudio();
        setBuffer("");
        showMessage("");
        setStatus(t("jukebox-retrying", "RETRYING {station} STATION", { station: GENRES[genre].label.toUpperCase() }), "");
        updateGenreDisplay();
        renderQueue();
        await startStation();
      } finally {
        state.retrying = false; if (!disposed) setControls();
      }
    }

    function clearCurrentAudio() {
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
      if (state.objectUrl) URL.revokeObjectURL(state.objectUrl);
      state.objectUrl = null;
      state.current = null;
    }

    function activateGenre(value) {
      if (disposed || !GENRES[value]) { closeGenreMenu(true); return; }
      if (state.retrying) { closeGenreMenu(true); return; }
      closeGenreMenu(true);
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
      cancelFlights();
      state.primed = false;
      clearCurrentAudio();
      showMessage("");
      updateGenreDisplay();
      renderQueue();
      setStatus(t("jukebox-tuning", "TUNING {station} STATION", { station: GENRES[value].label.toUpperCase() }),
        wasActive
          ? "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK"
          : t("jukebox-press-play-station", "PRESS PLAY TO START {station}", { station: GENRES[value].label.toUpperCase() }));
      state.stationActive = wasActive;
      if (wasActive) generateNext();
      else if (!state.engineReady && !state.current) {
        state.retryGenre = value;
        setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"),
          t("jukebox-engine-unavailable-detail", "Music generation is not configured. Press Retry when the engine is ready."));
        showMessage(t("jukebox-engine-unavailable-message", "The music engine is unavailable. Your station is preserved; retry when it is ready."));
      }
      setControls();
    }

    function clearSession() {
      state.queue = [];
      state.primed = false;
      state.token += 1;
      state.stationActive = false;
      state.pending = null;
      state.advancePromise = null;
      inFlight = Object.create(null);
      requests.abortAll();
      clearCurrentAudio();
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
      activateGenre: activateGenre,
      clearSession: clearSession,
      dispose: function () { if (!disposed) { disposed = true; clearSession(); } }
    };
  }

  window.GBJukeboxPlayback = { create: create };
})(window);
