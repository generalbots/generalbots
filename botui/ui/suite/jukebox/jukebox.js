(function () {
    "use strict";

    if (window.GBAppLifecycle) GBAppLifecycle.begin("jukebox");
    var root = document.getElementById("jukeboxApp");
    if (!root) return;

    var STORAGE_KEY = "gb_jukebox_station_v1";
    var BUFFER_TARGET = 2;
    var HELPERS = window.GBJukeboxHelpers || {};
    var GENRES = HELPERS.GENRES || {};
    var apiFetch = HELPERS.apiFetch;
    var audioBlob = HELPERS.audioBlob;
    var buildPayload = HELPERS.buildPayload;
    var loadVolume = HELPERS.loadVolume;
    var saveVolume = HELPERS.saveVolume;
    var resizeHostWindow = HELPERS.resizeHostWindow;
    var nowPlayingText = HELPERS.nowPlayingText;
    var trackFromResult = HELPERS.trackFromResult;
    var trackDetail = HELPERS.trackDetail;
    var queueMarkup = HELPERS.queueMarkup;
    var chatContext = HELPERS.chatContext;
    var previewText = HELPERS.previewText;
    var storedGenre = typeof HELPERS.loadGenre === "function" ? HELPERS.loadGenre(STORAGE_KEY) : "ambient";
    var savedGenre = GENRES[storedGenre] ? storedGenre : "ambient";
    var fixtureMode = typeof HELPERS.wantsFixture === "function" && HELPERS.wantsFixture(window.location.search);
    var assistant = window.GBJukeboxAssistantBridge || null;
    var playback = null;
    var disposed = false;
    var pollTimer = null;
    var engineController = null;
    var offDispose = null;

    var state = {
        genre: savedGenre,
        highlighted: savedGenre,
        stationActive: false,
        engineReady: false,
        engineState: "checking",
        fixture: fixtureMode,
        queue: [],
        current: null,
        pending: null,
        objectUrl: null,
        sequence: 0,
        primed: false,
        token: 0,
        retryGenre: null,
        retrying: false,
        advancePromise: null
    };

    var audio = document.getElementById("jukeboxAudio");
    var playButton = document.getElementById("jukeboxPlay");
    var nextButton = document.getElementById("jukeboxNext");
    var stopButton = document.getElementById("jukeboxStop");
    var retryButton = document.getElementById("jukeboxRetry");
    var volumeInput = document.getElementById("jukeboxVolume");
    var volumeDown = document.getElementById("jukeboxVolumeDown");
    var volumeUp = document.getElementById("jukeboxVolumeUp");
    var genreTrigger = document.getElementById("jukeboxGenreTrigger");
    var genreMenu = document.getElementById("jukeboxGenreMenu");
    var progress = document.getElementById("jukeboxProgress");
    var bufferStatus = document.getElementById("jukeboxBuffer");
    var previewBar = document.getElementById("jukeboxPreview");
    var previewLabel = document.getElementById("jukeboxPreviewText");
    var tuneButton = document.getElementById("jukeboxTune");
    var playIcon = document.getElementById("jukeboxPlayIcon");
    var playLabel = document.getElementById("jukeboxPlayLabel");
    var emptyState = root.querySelector(".jukebox-tape .gb-state");

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function saveGenre() {
        if (typeof HELPERS.saveGenre === "function") HELPERS.saveGenre(STORAGE_KEY, state.genre);
    }

    function apiUrl(url) { return typeof HELPERS.withFixture === "function" ? HELPERS.withFixture(url, state.fixture) : url; }

    function setBuffer(message) {
        if (!bufferStatus) return;
        bufferStatus.textContent = message || "";
        bufferStatus.hidden = !message;
    }

    function paintNowPlaying() {
        var label = document.getElementById("jukeboxNowPlaying");
        if (!label) return;
        var playing = state.stationActive && !audio.paused && !audio.ended;
        label.textContent = nowPlayingText(state.current, playing, !!state.current && !state.stationActive, t);
    }

    function setStatus(title, detail) {
        document.getElementById("jukeboxTrackTitle").textContent = title;
        document.getElementById("jukeboxTrackStatus").textContent = detail;
    }

    function showMessage(message) {
        var box = document.getElementById("jukeboxMessage");
        box.textContent = message || "";
        box.hidden = !message;
    }

    function setControls() {
        var playing = !audio.paused && !audio.ended;
        playButton.disabled = !!state.retrying || (!state.engineReady && !state.current);
        if (nextButton) nextButton.disabled = !state.queue.length || !!state.advancePromise || !!state.retrying;
        stopButton.disabled = !state.stationActive && !state.current;
        retryButton.hidden = !state.retryGenre;
        if (retryButton) retryButton.disabled = !!state.retrying;
        root.classList.toggle("is-playing", playing);
        root.classList.toggle("is-tuning", state.stationActive && !state.current && !!state.pending);
        var mode = playing ? "pause" : (state.stationActive && state.current ? "resume" : "play");
        if (playIcon) {
            playIcon.setAttribute("d", mode === "pause"
                ? "M7 5h3v14H7zM14 5h3v14h-3z"
                : "M7 4.5v15l12-7.5z");
        }
        if (playLabel) playLabel.textContent = t("jukebox-" + mode, mode.toUpperCase());
        playButton.setAttribute("aria-label",
            t("jukebox-play-toggle-label", "Play or pause the instrumental station"));
        paintNowPlaying();
    }

    function renderQueue() {
        var list = document.getElementById("jukeboxQueue");
        var entries = [];
        if (state.current) {
            entries.push({
                title: state.current.title,
                status: audio.paused ? t("jukebox-queue-ready", "READY") : t("jukebox-queue-playing", "PLAY"),
                detail: trackDetail(state.current),
                current: true
            });
        }
        state.queue.forEach(function (track) {
            entries.push({
                title: track.title,
                status: t("jukebox-queue-ready", "READY"),
                detail: trackDetail(track),
                ready: true,
                trackId: track.id
            });
        });
        if (state.pending) {
            entries.push({
                title: state.pending.title,
                status: state.pending.status === "queued"
                    ? t("jukebox-queue-queued", "QUEUE")
                    : t("jukebox-queue-rendering", "RENDER"),
                pending: true
            });
        }
        document.getElementById("jukeboxQueueCount").textContent =
            t("jukebox-queue-count", "{count} READY", { count: state.queue.length });
        if (!entries.length) {
            list.innerHTML = "";
            if (emptyState) emptyState.hidden = false;
            return;
        }
        if (emptyState) emptyState.hidden = true;
        list.innerHTML = queueMarkup(entries, t);
    }

    function selectionContext() {
        var chosen = GENRES[state.highlighted];
        return chatContext(chosen.label, HELPERS.genreOptions(), t);
    }

    function updateGenreDisplay() {
        var active = GENRES[state.genre];
        var chosen = GENRES[state.highlighted];
        document.getElementById("jukeboxGenreValue").textContent = chosen.label;
        document.getElementById("jukeboxStationLabel").textContent = active.label.toUpperCase();
        genreMenu.querySelectorAll("[data-genre]").forEach(function (button) {
            button.setAttribute("aria-selected", String(button.dataset.genre === state.highlighted));
        });
        var differs = state.highlighted !== state.genre;
        if (previewBar) {
            previewBar.hidden = !differs;
            if (differs && previewLabel) {
                previewLabel.textContent = previewText(chosen.label, state.stationActive, active.label, t);
            }
        }
        if (tuneButton) {
            tuneButton.textContent = t("jukebox-tune", "TUNE {station}",
                { station: chosen.label.toUpperCase() });
        }
        if (assistant) assistant.update({ context: selectionContext() });
    }

    function highlightGenre(value) {
        if (!GENRES[value]) return;
        state.highlighted = value;
        updateGenreDisplay();
    }

    function openGenreMenu() {
        genreMenu.hidden = false;
        genreTrigger.setAttribute("aria-expanded", "true");
        var selected = genreMenu.querySelector('[data-genre="' + state.highlighted + '"]');
        if (selected) selected.focus();
    }

    function closeGenreMenu(restoreFocus) {
        var wasOpen = !genreMenu.hidden;
        genreMenu.hidden = true;
        genreTrigger.setAttribute("aria-expanded", "false");
        if (restoreFocus && wasOpen) genreTrigger.focus();
    }

    function toggleGenreMenu() {
        if (genreMenu.hidden) openGenreMenu();
        else closeGenreMenu(true);
    }

    function activateGenre(value) {
        if (playback) playback.activateGenre(value);
    }

    async function checkEngine() {
        if (disposed) return;
        if (engineController) {
            try { engineController.abort(); } catch (error) { /* already aborted */ }
            engineController = null;
        }
        var controller = typeof AbortController === "function" ? new AbortController() : null;
        engineController = controller;
        var badge = document.getElementById("jukeboxEngine");
        var label = document.getElementById("jukeboxEngineLabel");
        state.engineState = "checking";
        badge.dataset.state = "checking";
        label.textContent = t("jukebox-status-check", "CHECK");
        try {
            var result = await apiFetch(apiUrl("/api/jukebox/health"), controller ? { signal: controller.signal } : undefined);
            if (disposed || engineController !== controller) return;
            state.engineReady = Boolean(result && (result.ready || result.healthy));
            state.fixture = Boolean(result && (result.fixture === true || result.engine === "fixture"));
            state.engineState = state.engineReady ? "ready" : "unavailable";
            badge.dataset.state = state.engineReady ? "online" : "offline";
            var statusKey = state.fixture ? ["jukebox-status-fixture", "LOCAL FIXTURE"] : ["jukebox-status-online", "ACE READY"];
            label.textContent = state.engineReady ? t(statusKey[0], statusKey[1]) : t("jukebox-status-offline", "OFFLINE");
            if (!state.engineReady) {
                state.retryGenre = state.genre;
                if (!state.current) setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"), t("jukebox-engine-unavailable-detail", "Music generation is not configured. Press Retry when the engine is ready."));
                showMessage(t("jukebox-engine-unavailable-message", "The music engine is unavailable. Your station is preserved; retry when it is ready."));
            } else if (!state.current && !state.stationActive) {
                setStatus(t("jukebox-select-genre", "SELECT A GENRE"), t("jukebox-press-play-hint", "PRESS PLAY TO START THE STATION"));
                showMessage("");
            }
            setControls();
        } catch (error) {
            if (disposed || engineController !== controller || (error && error.name === "AbortError")) return;
            state.engineState = "unavailable"; state.engineReady = false;
            state.retryGenre = state.genre;
            badge.dataset.state = "offline";
            label.textContent = t("jukebox-status-offline", "OFFLINE");
            if (!state.current) setStatus(t("jukebox-engine-unavailable-title", "ENGINE UNAVAILABLE"), t("jukebox-engine-unavailable-detail", "Music generation is not configured. Press Retry when the engine is ready."));
            showMessage(t("jukebox-engine-unavailable-message", "The music engine is unavailable. Your station is preserved; retry when it is ready."));
            setControls();
        } finally {
            if (engineController === controller) engineController = null;
        }
    }

    function applyVolume(value, persist) {
        var clamped = Math.max(0, Math.min(100, Number(value) || 0));
        volumeInput.value = String(clamped);
        audio.volume = clamped / 100;
        if (persist) saveVolume(clamped);
        return clamped;
    }

    function recheckAssistant() {
        if (disposed || !GENRES[state.highlighted] || !document.getElementById("jukeboxApp")) {
            return {
                allowed: false,
                message: t("jukebox-chat-unavailable",
                    "This station is no longer available. Choose it again.")
            };
        }
        return { allowed: true };
    }

    root.addEventListener("keydown", function (event) {
        if (disposed || event.defaultPrevented || event.code !== "Space" || !genreMenu.hidden) return;
        var tag = event.target && event.target.tagName ? event.target.tagName.toLowerCase() : "";
        if (tag === "input" || tag === "textarea" || tag === "select" || tag === "button") return;
        event.preventDefault();
        if (playback) playback.togglePlayback();
    });

    root.addEventListener("click", function (event) {
        if (disposed) return;
        var action = event.target.closest ? event.target.closest("[data-queue-action]") : null;
        if (!action || !root.contains(action) || !playback) return;
        event.preventDefault();
        var trackId = action.getAttribute("data-track-id");
        if (action.getAttribute("data-queue-action") === "play-next") {
            playback.queueTrackNext(trackId);
        } else if (action.getAttribute("data-queue-action") === "remove") {
            playback.removeTrack(trackId);
        }
    });

    audio.addEventListener("play", function () { if (!disposed) { setControls(); renderQueue(); } });
    audio.addEventListener("pause", function () { if (!disposed) { setControls(); renderQueue(); } });
    audio.addEventListener("timeupdate", function () {
        if (disposed) return;
        var ratio = audio.duration ? audio.currentTime / audio.duration : 0;
        progress.style.width = (ratio * 100) + "%";
        document.getElementById("jukeboxClock").textContent = HELPERS.formatTime(audio.currentTime);
    });
    audio.addEventListener("ended", function () {
        if (disposed) return;
        state.current = null;
        progress.style.width = "0";
        document.getElementById("jukeboxClock").textContent = "00:00";
        renderQueue();
        if (state.stationActive && playback) playback.startStation();
        else setControls();
    });

    function clearSession() {
        if (disposed || !playback) return;
        if (engineController) engineController.abort();
        engineController = null;
        playback.clearSession();
        playback.stopStation();
        showMessage("");
    }
    window.addEventListener("gb:session:cleared", clearSession);
    window.addEventListener("gb:auth:logout", clearSession);

    function disposeJukebox() {
        if (disposed) return;
        disposed = true;
        window.removeEventListener("gb:session:cleared", clearSession);
        window.removeEventListener("gb:auth:logout", clearSession);
        if (offDispose) {
            try { offDispose(); } catch (error) { /* already disposed */ }
            offDispose = null;
        }
        if (pollTimer) { clearInterval(pollTimer); pollTimer = null; }
        if (engineController) {
            try { engineController.abort(); } catch (error) { /* already aborted */ }
            engineController = null;
        }
        if (playback && typeof playback.dispose === "function") playback.dispose();
    }

    function bindLifecycle() {
        if (!window.GBAppLifecycle) return;
        var key = typeof GBAppLifecycle.instanceId === "function" ? GBAppLifecycle.instanceId(root) : "";
        if (!key && typeof GBAppLifecycle.hostInstance === "function") key = GBAppLifecycle.hostInstance();
        if (key && typeof GBAppLifecycle.onDispose === "function") {
            offDispose = GBAppLifecycle.onDispose(key, disposeJukebox);
        } else if (typeof GBAppLifecycle.onCleanup === "function") {
            GBAppLifecycle.onCleanup("jukebox", disposeJukebox);
        }
    }

    function pollTick() {
        if (disposed) return;
        if (typeof root.isConnected === "boolean" && !root.isConnected) {
            disposeJukebox();
            return;
        }
        if (playback) playback.pollPending();
    }

    clearInterval(window.__jukeboxPollTimer);
    pollTimer = setInterval(pollTick, 3500);

    resizeHostWindow(root);
    applyVolume(loadVolume(), false);
    updateGenreDisplay();
    renderQueue();
    setControls();
    checkEngine();

    playback = window.GBJukeboxPlayback ? window.GBJukeboxPlayback.create({
        state: state,
        audio: audio,
        GENRES: GENRES,
        BUFFER_TARGET: BUFFER_TARGET,
        t: t,
        apiFetch: apiFetch,
        audioBlob: audioBlob,
        createRequestScope: HELPERS.createRequestScope,
        buildPayload: buildPayload,
        apiUrl: apiUrl,
        trackFromResult: trackFromResult,
        trackDetail: trackDetail,
        setStatus: setStatus,
        setBuffer: setBuffer,
        renderQueue: renderQueue,
        setControls: setControls,
        showMessage: showMessage,
        updateGenreDisplay: updateGenreDisplay,
        saveGenre: saveGenre,
        closeGenreMenu: closeGenreMenu,
        checkEngine: checkEngine
    }) : null;

    bindLifecycle();

    if (window.GBJukeboxStation) {
        window.GBJukeboxStation.create({
            root: root,
            state: state,
            genreMenu: genreMenu,
            genreTrigger: genreTrigger,
            playButton: playButton,
            nextButton: nextButton,
            stopButton: stopButton,
            retryButton: retryButton,
            tuneButton: tuneButton,
            volumeInput: volumeInput,
            volumeDown: volumeDown,
            volumeUp: volumeUp,
            activateGenre: activateGenre,
            highlightGenre: highlightGenre,
            toggleGenreMenu: toggleGenreMenu,
            closeGenreMenu: closeGenreMenu,
            applyVolume: applyVolume,
            togglePlayback: function () { if (playback) playback.togglePlayback(); },
            playNextReady: function () { if (playback) playback.playNextReady(); },
            stopStation: function () { if (playback) playback.stopStation(); },
            retryStation: function () { if (playback) playback.retryStation(); }
        });
    }

    var assistantHost = document.getElementById("jukeboxAssistant");
    if (assistant && assistantHost) {
        assistant.attach(assistantHost, {
            name: t("jukebox-station", "Station"),
            question: t("jukebox-assistant-question", "Suggest a station for this activity"),
            context: selectionContext,
            recheck: recheckAssistant
        });
        assistant.update({ context: selectionContext() });
    }
})();
