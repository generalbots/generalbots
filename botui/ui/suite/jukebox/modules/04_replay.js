"use strict";

(function (window) {
  if (window.GBJukeboxReplay) return;

  function create(deps, clearCurrentAudio, startStation) {
    var state = deps.state;
    var audio = deps.audio;
    var GENRES = deps.GENRES;
    var t = deps.t;
    var audioBlob = deps.audioBlob;
    var trackDetail = deps.trackDetail;
    var showMessage = deps.showMessage;
    var setStatus = deps.setStatus;
    var setBuffer = deps.setBuffer;
    var setControls = deps.setControls;
    var renderQueue = deps.renderQueue;

    async function replayTrack(track) {
      if (state.advancePromise) return null;
      var snapshot = state.replay && state.replay.station;
      if (!snapshot) {
        snapshot = {
          track: state.current, url: state.objectUrl, time: audio.currentTime,
          active: state.stationActive, playing: !audio.paused && !audio.ended
        };
        state.objectUrl = null; // Keep the interrupted recording until returning to the station.
      }
      var request = { station: snapshot };
      state.replay = request;
      state.stationActive = false;
      clearCurrentAudio();
      showMessage("");
      setStatus(track.title, t("jukebox-loading-track", "LOADING"));
      setBuffer(t("jukebox-loading-track", "LOADING") + "…");
      setControls();
      renderQueue();
      try {
        var blob = await audioBlob(track.path);
        if (state.replay !== request) return null;
        state.objectUrl = URL.createObjectURL(blob);
        state.current = track;
        audio.src = state.objectUrl;
        audio.load();
        await audio.play();
        if (state.replay !== request) return null;
        setStatus(track.title, t("jukebox-library-replay", "Replay"));
        return "available";
      } catch (error) {
        if (state.replay !== request) return null;
        var expired = error.status === 404 || error.status === 410;
        var message = expired
          ? t("jukebox-library-expired", "This recording has expired or was removed.")
          : t("jukebox-library-replay-failed", "Could not play this recording. Try again.");
        setStatus(track.title, message);
        showMessage(message);
        return expired ? "expired" : null;
      } finally {
        if (state.replay === request) {
          setBuffer("");
          renderQueue();
          setControls();
        }
      }
    }

    function restoreStation() {
      if (!state.replay) return null;
      var snapshot = state.replay.station;
      state.replay = null;
      clearCurrentAudio();
      state.current = snapshot.track;
      state.objectUrl = snapshot.url;
      state.stationActive = snapshot.active;
      if (snapshot.url && snapshot.track) {
        audio.src = snapshot.url;
        audio.load();
        audio.currentTime = snapshot.time;
      }
      showMessage("");
      setBuffer("");
      setStatus(snapshot.track ? snapshot.track.title : GENRES[state.genre].label,
        snapshot.track ? trackDetail(snapshot.track) : t("jukebox-press-play-hint", "PRESS PLAY TO START THE STATION"));
      setControls();
      renderQueue();
      return snapshot;
    }

    async function returnToStation() {
      var snapshot = restoreStation();
      if (!snapshot || !snapshot.active) return;
      if (snapshot.track && snapshot.playing) {
        try { await audio.play(); }
        catch (error) { showMessage(t("jukebox-library-replay-failed", "Could not play this recording. Try again.")); }
      } else if (!snapshot.track) {
        await startStation();
      }
    }

    return { replayTrack: replayTrack, restoreStation: restoreStation, returnToStation: returnToStation };
  }

  window.GBJukeboxReplay = { create: create };
})(window);
