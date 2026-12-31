"use strict";

// #3520 — the JukeBox radio engine: render queue, load a track, play it and
// keep the station state truthful when a request fails. UI-only module: it
// receives the DOM actions from jukebox.js so both files stay small.
(function (window) {
  if (window.GBJukeboxPlayback) return;

  function create(deps) {
    var state = deps.state, audio = deps.audio, GENRES = deps.GENRES, BUFFER_TARGET = deps.BUFFER_TARGET;
    var t = deps.t, apiFetch = deps.apiFetch, audioBlob = deps.audioBlob, buildPayload = deps.buildPayload;
    var apiUrl = typeof deps.apiUrl === "function" ? deps.apiUrl : function (url) { return url; };
    var trackFromResult = deps.trackFromResult, trackDetail = deps.trackDetail, setStatus = deps.setStatus;
    var setBuffer = deps.setBuffer, renderQueue = deps.renderQueue, setControls = deps.setControls;
    var showMessage = deps.showMessage, updateGenreDisplay = deps.updateGenreDisplay;
    var saveGenre = deps.saveGenre, closeGenreMenu = deps.closeGenreMenu;
    var disposed = false, inFlight = Object.create(null);
    var requests = (deps.createRequestScope || window.GBJukeboxHelpers.createRequestScope)();

    function isCancelled(error, token) {
      return disposed || token !== state.token || !!(error && error.name === "AbortError");
    }
    function isAlive(token) { return !disposed && token === state.token; }
    function cancelFlights() {
      Object.keys(inFlight).forEach(function (key) {
        var flight = inFlight[key];
        delete inFlight[key];
        if (flight && flight.request) { requests.drop(flight.request); flight.request.abort(); }
      });
    }

    async function generateNext() {
      if (disposed || state.singleTrack || state.pending || state.queue.length >= BUFFER_TARGET) return;
      state.sequence += 1;
      var payload = buildPayload(GENRES[state.genre], state.sequence);
      var requestedGenre = state.genre;
      var token = state.token;
      state.pending = { id: "pending-" + String(state.sequence), title: payload.title, genre: requestedGenre, status: "queued", job_id: null };
      if (!state.current) setStatus("COMPOSING " + GENRES[requestedGenre].label.toUpperCase(), "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK");
      setBuffer(t("jukebox-buffering", "BUFFERING") + "…");
      renderQueue();
      setControls();
      var request = requests.make();
      try {
        var created = await apiFetch(apiUrl("/api/jukebox/generate"), { method: "POST", body: JSON.stringify(payload), signal: request.signal });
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
        var result = await apiFetch(apiUrl("/api/jukebox/jobs/" + encodeURIComponent(pending.job_id)), { signal: request.signal });
        if (disposed || inFlight[jobKey] !== flight) return;
        if (state.pending !== pending || token !== state.token) return;
        pending.status = result.status;
        if (result.status === "failed") throw new Error(result.error || "Music generation failed");
        if (result.status !== "succeeded") { renderQueue(); return; }
        if (!(result.tracks || []).length) throw new Error(t("jukebox-no-track", "The engine returned no track. Press retry."));
        state.pending = null;
        if (pending.genre !== state.genre) return;
        (result.tracks || []).forEach(function (track, index) {
          var ready = trackFromResult(track, pending, index);
          state.queue.push(ready);
          if (typeof deps.onTrackReady === "function") deps.onTrackReady(ready, pending);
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

    function audioSourceUrl(path) {
      return "/api/jukebox/audio?path=" + encodeURIComponent(path);
    }

    function waitForAudioSource(request) {
      return new Promise(function (resolve) {
        if (typeof audio.addEventListener !== "function") { resolve(true); return; }
        var settled = false;
        var timer = setTimeout(function () { finish(true); }, 3000);
        function finish(value) {
          if (settled) return;
          settled = true;
          clearTimeout(timer);
          if (typeof audio.removeEventListener === "function") {
            audio.removeEventListener("loadedmetadata", onReady);
            audio.removeEventListener("canplay", onReady);
            audio.removeEventListener("error", onError);
          }
          if (request && request.signal && typeof request.signal.removeEventListener === "function") {
            request.signal.removeEventListener("abort", onAbort);
          }
          resolve(value);
        }
        function onReady() { finish(true); }
        function onError() { finish(false); }
        function onAbort() { finish(null); }
        audio.addEventListener("loadedmetadata", onReady);
        audio.addEventListener("canplay", onReady);
        audio.addEventListener("error", onError);
        if (request && request.signal && typeof request.signal.addEventListener === "function") {
          request.signal.addEventListener("abort", onAbort);
        }
      });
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
        var ready = await waitForAudioSource(request);
        if (ready === null || disposed || token !== state.token) return false;
        if (!ready) {
          // A blob: media URL is rejected when the deployed CSP falls back to
          // default-src 'self' without media-src blob:. The same-origin audio
          // endpoint is always allowed by 'self', so fall back to it directly
          // instead of failing playback with MEDIA_ERR_SRC_NOT_SUPPORTED.
          if (state.objectUrl) URL.revokeObjectURL(state.objectUrl);
          state.objectUrl = null;
          audio.src = audioSourceUrl(track.path);
          audio.load();
          ready = await waitForAudioSource(request);
          if (ready === null || disposed || token !== state.token) return false;
          if (!ready) throw new Error("Generated audio could not be loaded.");
        }
        state.current = track;
        var genre = GENRES[track.genre] || GENRES[state.genre] || GENRES.ambient;
        var mode = track.mode || "instrumental";
        var source = mode === "song" ? t("jukebox-fixture-song", "LOCAL FIXTURE SONG") : mode === "vocal_variation" ? t("jukebox-fixture-variation", "LOCAL FIXTURE VOCAL VARIATION") : t("jukebox-fixture-instrumental", "LOCAL FIXTURE");
        if (!track.fixture) source = mode === "song" ? t("jukebox-source-song", "ACE-STEP SONG") : mode === "vocal_variation" ? t("jukebox-source-variation", "ACE-STEP VOCAL VARIATION") : "ACE-STEP INSTRUMENTAL";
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
      if (disposed || !state.stationActive || state.singleTrack) return;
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
      if (!state.queue.length) { setControls(); return; }
      state.stationActive = true;
      state.singleTrack = false;
      await playNext(true);
      if (disposed) return;
      updateGenreDisplay();
    }

    function queueTrackNext(trackId) {
      if (state.advancePromise || state.retrying) return false;
      return moveTrackNext(trackId);
    }

    async function playTrackNow(track) {
      if (disposed || !track || !track.path) return false;
      state.token += 1;
      var token = state.token;
      state.queue = []; state.pending = null; state.primed = false; state.retryGenre = null;
      state.stationActive = true; state.singleTrack = true;
      cancelFlights();
      showMessage(""); updateGenreDisplay(); renderQueue(); setControls();
      try {
        if (!await loadTrack(track, token)) return false;
        if (!isAlive(token)) return false;
        try {
          await audio.play();
        } catch (error) {
          if (error && error.name === "NotAllowedError") setStatus(track.title.toUpperCase(), "TRACK READY • PRESS PLAY TO BEGIN");
          else if (!disposed) showMessage(error.message || "Playback could not start.");
        }
        if (!isAlive(token)) return false;
        showMessage("");
        renderQueue();
        setControls();
        return true;
      } catch (error) {
        if (isCancelled(error, token)) return false;
        state.current = null; state.stationActive = false; state.singleTrack = false;
        showMessage(error.message || "Generated audio could not be played.");
        setStatus("TRACK UNAVAILABLE", "PRESS PLAY TO TRY AGAIN");
        setBuffer(""); renderQueue(); setControls();
        return false;
      }
    }

    async function startStation() {
      if (disposed) return;
      state.singleTrack = false;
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
      if (!state.stationActive) {
        if (state.singleTrack && state.current && audio.src && !audio.ended) {
          state.stationActive = true;
          try { await audio.play(); } catch (error) { if (!disposed) showMessage(error.message || "Playback could not resume."); }
          if (!disposed) { setControls(); renderQueue(); }
          return;
        }
        await startStation();
        return;
      }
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
      state.token += 1; state.pending = null; state.stationActive = false; state.retryGenre = null;
      cancelFlights();
      audio.pause();
      if (audio.currentTime) audio.currentTime = 0;
      setBuffer("");
      if (state.current) setStatus(state.current.title.toUpperCase(), t("jukebox-stopped-resume", "STOPPED · PRESS PLAY TO RESUME"));
      else setStatus("STATION STOPPED", "SELECT A GENRE OR PRESS PLAY");
      setControls(); renderQueue(); updateGenreDisplay();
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
        state.retryGenre = null; state.token += 1;
        state.queue = []; state.pending = null; state.singleTrack = false; state.primed = false;
        cancelFlights();
        state.genre = genre; state.highlighted = genre;
        saveGenre();
        if (!state.current) clearCurrentAudio();
        setBuffer(""); showMessage("");
        setStatus(t("jukebox-retrying", "RETRYING {station} STATION", { station: GENRES[genre].label.toUpperCase() }), "");
        updateGenreDisplay(); renderQueue();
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
      state.token += 1; state.genre = value; state.highlighted = value; state.retryGenre = null;
      saveGenre();
      state.queue = []; state.pending = null; state.singleTrack = false; state.primed = false;
      cancelFlights();
      clearCurrentAudio();
      showMessage(""); updateGenreDisplay(); renderQueue();
      var activeLabel = GENRES[value].label.toUpperCase();
      setStatus(t("jukebox-tuning", "TUNING {station} STATION", { station: activeLabel }),
        wasActive ? "INSTRUMENTAL ENGINE IS RENDERING THE NEXT TRACK"
          : t("jukebox-press-play-station", "PRESS PLAY TO START {station}", { station: activeLabel }));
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
      state.queue = []; state.primed = false; state.token += 1;
      state.stationActive = false; state.singleTrack = false;
      state.pending = null; state.advancePromise = null;
      inFlight = Object.create(null);
      requests.abortAll();
      clearCurrentAudio();
    }

    return {
      generateNext: generateNext, pollPending: pollPending, playTrackNow: playTrackNow,
      startStation: startStation, togglePlayback: togglePlayback, playNextReady: playNextReady,
      queueTrackNext: queueTrackNext, removeTrack: removeTrack, stopStation: stopStation,
      retryStation: retryStation, activateGenre: activateGenre, clearSession: clearSession,
      dispose: function () { if (!disposed) { disposed = true; clearSession(); } }
    };
  }

  window.GBJukeboxPlayback = { create: create };
})(window);
