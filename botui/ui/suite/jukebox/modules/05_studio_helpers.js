"use strict";

// #4748 — brief/song/instrumental/vocal-variation payload normalization,
// distinct library storage and export filename helpers. Pure functions so the
// offline regression can exercise them without a browser or server.
(function (window) {
  if (window.GBJukeboxStudioHelpers) return;

  var LIBRARY_KEY = "gb_jukebox_library_v1";
  var MAX_BRIEF = 2000;
  var MAX_LYRICS = 4000;
  var MAX_TITLE = 120;
  var MAX_LIBRARY = 100;

  function collapseText(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function limitChars(value, max) {
    var text = String(value == null ? "" : value);
    return Array.from ? Array.from(text).slice(0, max).join("") : text.slice(0, max);
  }

  function normalizeMode(value) {
    var raw = String(value == null ? "" : value).trim().toLowerCase().replace(/[-\s]+/g, "_");
    if (/^(instrumental|inst|radio|music_only|instrumental_radio)$/.test(raw)) return "instrumental";
    if (/^(vocal_variation|vocalvariation|variation|vocal_variant|remix_vocal)$/.test(raw)) return "vocal_variation";
    if (/^(song|full|vocal|vocals|complete|lyrics)$/.test(raw)) return "song";
    return "";
  }

  function normalizeDuration(value) {
    var parsed = typeof value === "number" ? value : parseFloat(String(value == null ? "" : value));
    if (!Number.isFinite(parsed) || parsed < 0) return 60;
    return Math.max(10, Math.min(600, Math.round(parsed)));
  }

  function firstValue(payload, names) {
    for (var i = 0; i < names.length; i += 1) {
      var value = payload[names[i]];
      if (value != null && value !== "") return value;
    }
    return null;
  }

  function normalizeBriefPayload(payload) {
    var input = payload && typeof payload === "object" ? payload : {};
    var brief = limitChars(collapseText(firstValue(input, ["brief", "description", "prompt", "idea", "text"])), MAX_BRIEF);
    var lyrics = limitChars(String(input.lyrics == null ? "" : input.lyrics).trim(), MAX_LYRICS);
    var source = limitChars(collapseText(firstValue(input, ["variation_of", "source_track_id", "source_job_id", "parent_track_id", "base_track_id", "source_audio_path"])), 200);
    var explicit = normalizeMode(firstValue(input, ["mode", "kind", "song_type", "generation_mode", "type"]));
    var instrumental = input.instrumental === true ? true : input.instrumental === false ? false : null;
    var variationFlag = input.vocal_variation === true || !!source;
    var mode = explicit || (variationFlag ? "vocal_variation" : instrumental === true ? "instrumental" : instrumental === false ? "song" : lyrics ? "song" : brief ? "song" : "instrumental");
    if (mode === "instrumental") lyrics = "";
    if (mode === "vocal_variation" && !brief && source) brief = limitChars("Vocal variation of " + source, MAX_BRIEF);
    var vocalStyle = collapseText(firstValue(input, ["vocal_style", "voice", "vocal_type", "vocal"]));
    if (mode === "vocal_variation" && !vocalStyle) vocalStyle = "expressive lead vocal";
    var title = collapseText(input.title);
    if (!title && brief) title = limitChars(brief, 60);
    var prompt = brief;
    if (mode === "vocal_variation" && brief) prompt = brief + ". Vocal variation with " + (vocalStyle || "expressive lead vocal");
    var out = {
      mode: mode, instrumental: mode === "instrumental", vocals: mode !== "instrumental",
      vocal_variation: mode === "vocal_variation", brief: brief, description: brief,
      prompt: prompt, lyrics: lyrics, duration: normalizeDuration(input.duration)
    };
    if (title) out.title = limitChars(title, MAX_TITLE);
    if (mode !== "instrumental" && vocalStyle) out.vocal_style = limitChars(vocalStyle, 120);
    if (mode === "vocal_variation" && source) { out.variation_of = source; out.source_track_id = source; }
    return out;
  }

  function buildBriefPayload(brief, mode, options) {
    var input = Object.assign({}, options || {});
    input.brief = brief;
    input.mode = normalizeMode(mode) || "song";
    if (!input.title && brief) input.title = limitChars(collapseText(brief), 60);
    if (!input.variation_of && input.source_track_id) input.variation_of = input.source_track_id;
    return normalizeBriefPayload(input);
  }

  function buildVariationPayload(sourceTrack, options) {
    var track = sourceTrack || {};
    var input = Object.assign({}, options || {});
    var sourceId = track.id || track.track_id || track.path || input.source_track_id || "";
    var baseTitle = collapseText(track.title);
    input.mode = "vocal_variation";
    input.variation_of = sourceId;
    input.source_track_id = sourceId;
    input.source_audio_path = track.path || input.source_audio_path || "";
    if (!input.title) input.title = baseTitle ? baseTitle + " (Vocal Variation)" : "Vocal Variation";
    if (!collapseText(input.brief)) input.brief = "Vocal variation of " + (baseTitle || sourceId || "the selected track");
    if (input.lyrics == null) input.lyrics = track.lyrics || "";
    if (!input.duration && Number.isFinite(track.duration) && track.duration > 0) input.duration = track.duration;
    return normalizeBriefPayload(input);
  }

  function normalizeLibraryEntry(track) {
    if (!track || typeof track !== "object") return null;
    var path = String(track.path || "").trim();
    if (!path) return null;
    var title = collapseText(track.title) || "Untitled track";
    var id = String(track.id || track.track_id || (path + "|" + title));
    var mode = normalizeMode(track.mode) || (track.instrumental === false ? (track.vocals ? "song" : "instrumental") : "instrumental");
    var entry = {
      id: id, path: path, title: title, genre: track.genre || "", mode: mode,
      fixture: !!track.fixture, brief: limitChars(collapseText(track.brief), MAX_BRIEF),
      lyrics: limitChars(String(track.lyrics == null ? "" : track.lyrics).trim(), MAX_LYRICS)
    };
    if (track.vocalStyle || track.vocal_style) entry.vocalStyle = collapseText(track.vocalStyle || track.vocal_style);
    if (track.variationOf || track.variation_of) entry.variationOf = String(track.variationOf || track.variation_of);
    if (Number.isFinite(track.duration) && track.duration > 0) entry.duration = Math.round(track.duration);
    if (track.meta && typeof track.meta === "object") entry.meta = track.meta;
    return entry;
  }

  function loadLibrary() {
    try {
      var parsed = JSON.parse(localStorage.getItem(LIBRARY_KEY) || "[]");
      if (!Array.isArray(parsed)) return [];
      var seen = Object.create(null);
      var entries = [];
      parsed.forEach(function (item) {
        var entry = normalizeLibraryEntry(item);
        if (!entry || seen[entry.id]) return;
        seen[entry.id] = true;
        entries.push(entry);
      });
      return entries.slice(0, MAX_LIBRARY);
    } catch (error) {
      return [];
    }
  }

  function saveLibrary(entries) {
    try {
      localStorage.setItem(LIBRARY_KEY, JSON.stringify((Array.isArray(entries) ? entries : []).slice(0, MAX_LIBRARY)));
      return true;
    } catch (error) {
      return false;
    }
  }

  function storeTrack(track) {
    var entry = normalizeLibraryEntry(track);
    var library = loadLibrary();
    if (!entry) return library;
    var index = -1;
    for (var i = 0; i < library.length; i += 1) {
      if (library[i].id === entry.id) { index = i; break; }
    }
    if (index === -1) library.push(entry);
    else library[index] = Object.assign({}, library[index], entry);
    saveLibrary(library);
    return library;
  }

  function removeLibraryTrack(id) {
    var library = loadLibrary().filter(function (entry) { return entry.id !== String(id); });
    saveLibrary(library);
    return library;
  }

  function isTrackStored(trackOrId) {
    var id = trackOrId && typeof trackOrId === "object" ? String(trackOrId.id || "") : String(trackOrId || "");
    if (!id) return false;
    return loadLibrary().some(function (entry) { return entry.id === id; });
  }

  function exportFilename(track) {
    var title = collapseText(track && track.title) || "jukebox-track";
    var safe = title.replace(/[^\w\-. ]+/g, "-").replace(/\s+/g, " ").replace(/-+/g, "-")
      .replace(/^[.\-\s]+|[.\-\s]+$/g, "");
    safe = limitChars(safe || "jukebox-track", 80).replace(/[.\-\s]+$/g, "");
    var path = String((track && track.path) || "");
    var match = /\.(wav|mp3|ogg|m4a|flac)(?:$|\?)/i.exec(path);
    var ext = match ? "." + match[1].toLowerCase() : ".wav";
    if (new RegExp("\\" + ext + "$", "i").test(safe)) return safe;
    return (safe || "jukebox-track") + ext;
  }

  var api = {
    LIBRARY_KEY: LIBRARY_KEY,
    normalizeMode: normalizeMode,
    normalizeDuration: normalizeDuration,
    normalizeBriefPayload: normalizeBriefPayload,
    buildBriefPayload: buildBriefPayload,
    buildVariationPayload: buildVariationPayload,
    normalizeLibraryEntry: normalizeLibraryEntry,
    loadLibrary: loadLibrary,
    saveLibrary: saveLibrary,
    storeTrack: storeTrack,
    addLibraryTrack: storeTrack,
    removeLibraryTrack: removeLibraryTrack,
    isTrackStored: isTrackStored,
    exportFilename: exportFilename
  };
  window.GBJukeboxStudioHelpers = api;
  if (window.GBJukeboxHelpers) Object.assign(window.GBJukeboxHelpers, api);
})(window);
