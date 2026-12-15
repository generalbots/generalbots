"use strict";

PL.timeline = (() => {
    let source = null;
    let editing = null;
    let lastEdit = null;
    let selectedChapter = -1;

    function isOpen() {
        const drawer = plElement("player-timeline");
        return !!drawer && !drawer.hidden;
    }

    function close(restoreFocus = false) {
        if (!isOpen()) return;
        plElement("player-timeline").hidden = true;
        const toggle = plElement("btn-player-timeline");
        toggle.setAttribute("aria-expanded", "false");
        if (restoreFocus && !toggle.disabled) toggle.focus();
    }

    function announce(message) {
        const region = plElement("player-timeline-status");
        if (region) region.textContent = message;
    }

    function storageError() {
        announce(plTr("player-bookmarks-storage-error", "Bookmark storage is unavailable. Your changes were not saved."));
    }

    function button(label, run, className = "player-timeline-action") {
        const element = document.createElement("button");
        element.type = "button";
        element.className = className;
        element.textContent = label;
        element.addEventListener("click", run);
        return element;
    }

    function isValidTime(time) {
        return Number.isFinite(time) && time >= 0 && Number.isFinite(PL.player?.duration) && time < PL.player.duration;
    }

    function canSeek(time) {
        if (!isValidTime(time)) return false;
        const ranges = PL.player.seekable;
        if (!ranges) return PL.seekable !== false;
        for (let index = 0; index < ranges.length; index += 1) {
            if (time >= ranges.start(index) && time <= ranges.end(index)) return true;
        }
        return false;
    }

    function refreshResume() {
        const resume = plElement("player-timeline-resume");
        const time = source?.returnAt;
        resume.hidden = !isValidTime(time) || time <= 0;
        if (!resume.hidden) {
            resume.textContent = plTr("player-timeline-continue", "Continue at {time}", { time: plFormatTime(time) });
        }
    }

    function jump(time, isResume = false) {
        if (!canSeek(time)) {
            announce(plTr("player-timeline-unseekable", "That time cannot be reached in the current media."));
            return;
        }
        if (!isResume && !source.hasJumped) {
            plSaveCurrentPosition();
            source.returnAt = plReadPosition(source.path);
            refreshResume();
        }
        const previousTarget = PL.markerSeekTarget;
        PL.markerSeekTarget = isResume ? null : time;
        try {
            PL.player.currentTime = time;
        } catch (error) {
            PL.markerSeekTarget = previousTarget;
            announce(plTr("player-timeline-unseekable", "That time cannot be reached in the current media."));
            return;
        }
        source.hasJumped = !isResume;
        announce(plTr("player-timeline-jumped", "Moved to {time}.", { time: plFormatTime(time) }));
    }

    function updateCurrent(media) {
        if (!source || !isOpen() || source.media !== media) return;
        const index = source.chapters.findIndex((cue) => cue.start <= media.currentTime && media.currentTime < cue.end);
        if (selectedChapter === index) return;
        const list = plElement("player-chapter-list");
        list.children[selectedChapter]?.firstElementChild?.removeAttribute("aria-current");
        list.children[index]?.firstElementChild?.setAttribute("aria-current", "true");
        const current = plElement("player-current-chapter");
        const chapter = source.chapters[index];
        current.hidden = !chapter;
        current.textContent = chapter ? plTr("player-chapter-current", "Current chapter: {name}", { name: chapter.label }) : "";
        selectedChapter = index;
    }

    function renderChapters() {
        const list = plElement("player-chapter-list");
        list.textContent = "";
        source.chapters.forEach((cue) => {
            const row = document.createElement("li");
            row.appendChild(button(`${plFormatTime(cue.start)} · ${cue.label}`, () => jump(cue.start), "player-timeline-destination"));
            list.appendChild(row);
        });
        plElement("player-chapter-empty").hidden = source.chapterLoading || source.chapters.length > 0;
        selectedChapter = -2;
        updateCurrent(PL.player);
    }

    function revision() {
        if (!source?.sample || !Number.isFinite(PL.player?.duration) || PL.player.duration <= 0) return "";
        return `${source.sample}:${Math.round(PL.player.duration * 1000)}`;
    }

    function renderBookmarks() {
        if (!source || !isOpen()) return;
        const list = plElement("player-bookmark-list");
        const empty = plElement("player-bookmark-empty");
        const active = list.contains(document.activeElement) ? document.activeElement : null;
        const focusKey = active?.dataset.bookmarkAction;
        let markers;
        try {
            markers = plReadBookmarks(source);
        } catch (error) {
            list.textContent = "";
            empty.hidden = true;
            storageError();
            return;
        }
        list.textContent = "";
        empty.hidden = markers.length > 0;
        const currentRevision = revision();
        markers.forEach((marker) => {
            const previousVersion = currentRevision && marker.revision !== currentRevision;
            const row = document.createElement("li");
            const actions = document.createElement("div");
            actions.className = "player-timeline-actions";
            const destination = button(`${plFormatTime(marker.start)} · ${marker.label}`, () => jump(marker.start), "player-timeline-destination");
            destination.disabled = !currentRevision || previousVersion || !isValidTime(marker.start);
            const edit = button(plTr("action-edit", "Edit"), () => showEditor(marker));
            edit.disabled = !currentRevision;
            const remove = button(plTr("action-remove", "Remove"), () => {
                if (apply(marker.id, marker, null)) plElement("player-bookmark-undo").focus();
            });
            [[destination, "jump"], [edit, "edit"], [remove, "remove"]].forEach(([control, action]) => {
                control.dataset.bookmarkAction = `${marker.id}:${action}`;
                if (action !== "jump") control.setAttribute("aria-label", `${control.textContent} · ${marker.label}`);
            });
            row.appendChild(destination);
            if (previousVersion) {
                const note = document.createElement("p");
                note.className = "player-timeline-note";
                note.textContent = plTr("player-bookmark-previous-revision", "Earlier file version. Edit to set a time in the current file.");
                row.appendChild(note);
            }
            actions.append(edit, remove);
            row.appendChild(actions);
            list.appendChild(row);
            if (focusKey) [destination, edit, remove].find((item) => item.dataset.bookmarkAction === focusKey)?.focus();
        });
    }

    function hideEditor(restoreFocus = false) {
        const form = plElement("player-bookmark-form");
        if (!form) return;
        form.hidden = true;
        const previousEdit = editing;
        editing = null;
        if (restoreFocus) {
            const controls = plElement("player-bookmark-list").querySelectorAll("[data-bookmark-action]");
            const previousButton = Array.from(controls).find((control) => control.dataset.bookmarkAction === `${previousEdit?.id}:edit`);
            (previousButton || plElement("player-bookmark-add")).focus();
        }
    }

    function showEditor(marker) {
        if (!source || !revision()) return;
        editing = marker || null;
        const start = marker ? marker.start : PL.player.currentTime;
        const label = plElement("player-bookmark-name");
        label.value = marker?.label || "";
        const time = plElement("player-bookmark-time");
        time.value = isValidTime(start) ? plBookmarkTimeInput(start) : "";
        plElement("player-bookmark-form").hidden = false;
        label.focus();
        label.select();
    }

    function write(id, before, after) {
        try {
            if (!plWriteBookmark(source, id, before, after)) {
                renderBookmarks();
                announce(plTr("player-bookmark-conflict", "This bookmark changed in another window. Review the latest version."));
                return false;
            }
        } catch (error) {
            storageError();
            return false;
        }
        return true;
    }

    function apply(id, before, after) {
        if (!write(id, before, after)) return false;
        lastEdit = { id, before, after };
        plElement("player-bookmark-undo").hidden = false;
        renderBookmarks();
        announce(after ? plTr("player-bookmark-saved", "Bookmark saved.") : plTr("player-bookmark-removed", "Bookmark removed."));
        return true;
    }

    function submit(event) {
        event.preventDefault();
        const label = plElement("player-bookmark-name").value.trim();
        const timeInput = plElement("player-bookmark-time");
        const start = plParseBookmarkTime(timeInput.value);
        if (!label) {
            announce(plTr("player-bookmark-name-required", "Enter a bookmark name."));
            plElement("player-bookmark-name").focus();
            return;
        }
        if (!isValidTime(start)) {
            announce(plTr("player-bookmark-time-invalid", "Enter a time within this file, such as 2:14."));
            timeInput.focus();
            return;
        }
        const currentRevision = revision();
        if (!source || !currentRevision) return;
        const id = editing?.id || window.crypto?.randomUUID?.() || `${Date.now()}-${Math.random().toString(36).slice(2)}`;
        if (apply(id, editing, { id, label, start, revision: currentRevision })) hideEditor(true);
    }

    function undo() {
        if (!lastEdit) return;
        const { id, before, after } = lastEdit;
        if (!write(id, after, before)) return;
        lastEdit = null;
        renderBookmarks();
        plElement("player-bookmark-undo").hidden = true;
        announce(plTr("player-bookmark-undone", "Bookmark change undone."));
        plElement("player-bookmark-add").focus();
    }

    function refreshChapters() {
        if (!source?.media) return;
        const chapters = plChapterDestinations(plNativeChapterCues(source.media.textTracks), source.embedded, source.media.duration);
        if (JSON.stringify(chapters) === JSON.stringify(source.chapters)) return;
        source.chapters = chapters;
        if (isOpen()) renderChapters();
    }

    function sync() {
        const toggle = plElement("btn-player-timeline");
        if (toggle) toggle.disabled = !PL.player || !source?.media;
        if (!isOpen()) return;
        const add = plElement("player-bookmark-add");
        add.disabled = !revision();
        plElement("player-bookmark-source-unavailable").hidden = !PL.player ||
            (Number.isFinite(PL.player.duration) && PL.player.duration > 0);
        refreshResume();
        renderBookmarks();
    }

    function reset() {
        source?.trackListeners?.abort();
        close();
        hideEditor();
        source = null;
        lastEdit = null;
        selectedChapter = -1;
        const undoButton = plElement("player-bookmark-undo");
        if (undoButton) undoButton.hidden = true;
    }

    function begin(entry) {
        if (entry.kind !== "audio" && entry.kind !== "video") return;
        const identity = plBookmarkIdentity();
        source = {
            identity, path: entry.path,
            chapters: [], embedded: [], sample: "", media: null, returnAt: null, chapterLoading: true,
        };
    }

    function attach(media, blob, extension) {
        if (!source || !media || !blob) return;
        const context = source;
        context.identity ||= plBookmarkIdentity();
        context.prefix = `gb-player-bookmark:${JSON.stringify([context.identity, PL_SCOPE, context.path])}:`;
        context.media = media;
        context.returnAt = plReadPosition(context.path);
        context.trackListeners = new AbortController();
        const signal = context.trackListeners.signal;
        const watched = new WeakSet();
        const readTracks = () => {
            for (const track of Array.from(media.textTracks || [])) {
                if (track.kind !== "chapters" || watched.has(track)) continue;
                watched.add(track);
                track.addEventListener("cuechange", refreshChapters, { signal });
                if (track.mode === "disabled") track.mode = "hidden";
            }
            refreshChapters();
        };
        media.textTracks?.addEventListener("addtrack", readTracks, { signal });
        media.textTracks?.addEventListener("removetrack", readTracks, { signal });
        media.addEventListener("loadeddata", readTracks, { signal });
        media.addEventListener("durationchange", () => { refreshChapters(); sync(); }, { signal });
        const checkIdentity = () => {
            if (source === context && context.identity && context.identity !== plBookmarkIdentity()) plStopPlayback();
        };
        window.addEventListener("gb:session:ready", checkIdentity, { signal });
        window.addEventListener("gb:session:cleared", checkIdentity, { signal });
        window.addEventListener("storage", (event) => {
            if (!event.key || event.key === "gb-local-identity") checkIdentity();
            if (source === context && (!event.key || event.key.startsWith(context.prefix))) renderBookmarks();
        }, { signal });
        checkIdentity();
        if (source !== context) return;
        readTracks();
        sync();
        plReadEmbeddedChapters(blob, extension, signal).then((chapters) => {
            if (source !== context) return;
            context.embedded = chapters;
            refreshChapters();
        }).catch(() => {}).finally(() => {
            if (source !== context) return;
            context.chapterLoading = false;
            if (isOpen()) plElement("player-chapter-empty").hidden = context.chapters.length > 0;
        });
        plMediaSample(blob).then((sample) => {
            if (source !== context) return;
            context.sample = sample;
            sync();
        }).catch(() => { if (source === context && isOpen()) storageError(); });
    }

    function bind() {
        const icon = plElement("player-timeline-icon");
        if (icon && window.GBIcons) icon.innerHTML = window.GBIcons.html("bookmark", 20);
        plOn("btn-player-timeline", "click", () => {
            if (isOpen()) { close(true); return; }
            if (!source?.media || PL.player !== source.media) return;
            plCloseDrawers();
            plElement("player-timeline").hidden = false;
            plElement("btn-player-timeline").setAttribute("aria-expanded", "true");
            announce("");
            renderChapters();
            sync();
            plElement("player-timeline-close").focus();
        });
        plOn("player-timeline-close", "click", () => close(true));
        plOn("player-timeline-resume", "click", () => jump(source.returnAt, true));
        plOn("player-bookmark-add", "click", () => showEditor(null));
        plOn("player-bookmark-cancel", "click", () => hideEditor(true));
        plOn("player-bookmark-use-current", "click", () => {
            if (!isValidTime(PL.player?.currentTime)) return;
            plElement("player-bookmark-time").value = plBookmarkTimeInput(PL.player.currentTime);
        });
        plOn("player-bookmark-form", "submit", submit);
        plOn("player-bookmark-undo", "click", undo);
    }

    return { begin, attach, updateCurrent, isOpen, close, bind, sync, reset };
})();
