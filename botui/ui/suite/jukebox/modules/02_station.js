"use strict";

// #3520 — genre station selection and transport wiring. Arrow keys only
// highlight a station; Enter/click explicitly tunes it. Volume has buttons so
// a touch user never has to drag the slider.
(function (window) {
  if (window.GBJukeboxStation) return;

  function create(deps) {
    var state = deps.state;
    var menu = deps.genreMenu;
    var trigger = deps.genreTrigger;

    function options() {
      return Array.prototype.slice.call(menu.querySelectorAll("[data-genre]"));
    }

    function optionFrom(event) {
      var option = event.target.closest("[data-genre]");
      return option && menu.contains(option) ? option : null;
    }

    function selectOption(option) {
      if (option) deps.activateGenre(option.dataset.genre);
    }

    function handleClick(event) {
      var option = optionFrom(event);
      if (!option) return;
      event.preventDefault();
      selectOption(option);
    }

    function handleHover(event) {
      var option = optionFrom(event);
      if (option && option.dataset.genre !== state.highlighted) {
        deps.highlightGenre(option.dataset.genre);
      }
    }

    function handleKey(event) {
      var list = options();
      if (event.key === "Tab") {
        // Return to the trigger before native Tab advances beyond the popup.
        deps.closeGenreMenu(true);
        return;
      }
      if (!list.length) return;
      if (event.key === "Home" || event.key === "End") {
        event.preventDefault();
        var edge = event.key === "Home" ? list[0] : list[list.length - 1];
        edge.focus();
        deps.highlightGenre(edge.dataset.genre);
        return;
      }
      var index = list.indexOf(document.activeElement);
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        var next = event.key === "ArrowDown" ? index + 1 : index - 1;
        if (next < 0) next = list.length - 1;
        if (next >= list.length) next = 0;
        list[next].focus();
        deps.highlightGenre(list[next].dataset.genre);
        return;
      }
      if (event.key === "Enter" || event.key === " ") {
        var chosen = document.activeElement.closest("[data-genre]");
        if (!chosen) return;
        event.preventDefault();
        selectOption(chosen);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        deps.closeGenreMenu(true);
      }
    }

    trigger.addEventListener("click", deps.toggleGenreMenu);
    trigger.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        deps.toggleGenreMenu();
      }
    });
    menu.addEventListener("click", handleClick);
    menu.addEventListener("mousemove", handleHover);
    menu.addEventListener("keydown", handleKey);
    deps.root.addEventListener("click", function (event) {
      if (!event.target.closest("#jukeboxGenre")) deps.closeGenreMenu(false);
    });

    deps.playButton.addEventListener("click", deps.togglePlayback);
    deps.nextButton.addEventListener("click", deps.playNextReady);
    deps.stopButton.addEventListener("click", deps.stopStation);
    deps.retryButton.addEventListener("click", deps.retryStation);
    deps.tuneButton.addEventListener("click", function () {
      deps.activateGenre(state.highlighted);
    });
    deps.volumeDown.addEventListener("click", function () {
      deps.applyVolume(Number(deps.volumeInput.value) - 10, true);
    });
    deps.volumeUp.addEventListener("click", function () {
      deps.applyVolume(Number(deps.volumeInput.value) + 10, true);
    });
    deps.volumeInput.addEventListener("input", function () {
      deps.applyVolume(deps.volumeInput.value, true);
    });

    function currentPlayback() {
      return typeof deps.getPlayback === "function" ? deps.getPlayback() : deps.playback;
    }

    deps.root.addEventListener("keydown", function (event) {
      if ((deps.isDisposed && deps.isDisposed()) || event.defaultPrevented || event.code !== "Space" || !menu.hidden) return;
      var tag = event.target && event.target.tagName ? event.target.tagName.toLowerCase() : "";
      if (tag === "input" || tag === "textarea" || tag === "select" || tag === "button") return;
      event.preventDefault();
      var engine = currentPlayback();
      if (engine) engine.togglePlayback();
    });

    deps.root.addEventListener("click", function (event) {
      if (deps.isDisposed && deps.isDisposed()) return;
      var action = event.target.closest ? event.target.closest("[data-queue-action]") : null;
      var engine = currentPlayback();
      if (!action || !deps.root.contains(action) || !engine) return;
      event.preventDefault();
      var trackId = action.getAttribute("data-track-id");
      if (action.getAttribute("data-queue-action") === "play-next") engine.queueTrackNext(trackId);
      else if (action.getAttribute("data-queue-action") === "remove") engine.removeTrack(trackId);
    });

    var audio = deps.audio;
    var progress = deps.progress;
    var clock = deps.clock;
    audio.addEventListener("play", function () {
      if (!(deps.isDisposed && deps.isDisposed())) { deps.setControls(); deps.renderQueue(); }
    });
    audio.addEventListener("pause", function () {
      if (!(deps.isDisposed && deps.isDisposed())) { deps.setControls(); deps.renderQueue(); }
    });
    audio.addEventListener("timeupdate", function () {
      if (deps.isDisposed && deps.isDisposed()) return;
      var ratio = audio.duration ? audio.currentTime / audio.duration : 0;
      progress.style.width = (ratio * 100) + "%";
      clock.textContent = window.GBJukeboxHelpers.formatTime(audio.currentTime);
    });
    audio.addEventListener("ended", function () {
      if (deps.isDisposed && deps.isDisposed()) return;
      deps.state.current = null;
      progress.style.width = "0";
      clock.textContent = "00:00";
      deps.renderQueue();
      var engine = currentPlayback();
      if (deps.state.stationActive && engine && !deps.state.singleTrack) engine.startStation();
      else {
        if (deps.state.singleTrack) { deps.state.stationActive = false; deps.state.singleTrack = false; }
        deps.setControls();
      }
    });
  }

  window.GBJukeboxStation = { create: create };
})(window);
