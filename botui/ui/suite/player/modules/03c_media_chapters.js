"use strict";

/* Chromium does not expose every MP4 chapter list as a TextTrack. Read the
   container's Nero chapter box from the already-downloaded media in that case. */
async function plFindMp4Box(blob, start, end, wanted, signal) {
    let offset = start;
    for (let boxes = 0; boxes < 4096 && offset + 8 <= end && !signal?.aborted; boxes += 1) {
        const header = new DataView(await blob.slice(offset, Math.min(end, offset + 16)).arrayBuffer());
        let size = header.getUint32(0);
        let headerSize = 8;
        if (size === 1) {
            if (header.byteLength < 16) break;
            size = Number(header.getBigUint64(8));
            headerSize = 16;
        } else if (size === 0) {
            size = end - offset;
        }
        if (size < headerSize || size > end - offset || !Number.isSafeInteger(size)) break;
        const type = String.fromCharCode(header.getUint8(4), header.getUint8(5), header.getUint8(6), header.getUint8(7));
        if (type === wanted) return { start: offset + headerSize, end: offset + size };
        offset += size;
    }
    return null;
}

function plDecodeMp4Chapters(bytes) {
    if (bytes.byteLength < 5) return [];
    const view = new DataView(bytes);
    const version = view.getUint8(0);
    if (version > 1) return [];
    let offset = version === 1 ? 8 : 4;
    if (offset >= bytes.byteLength) return [];
    const count = view.getUint8(offset++);
    const decoder = new TextDecoder();
    const chapters = [];
    for (let index = 0; index < count; index += 1) {
        if (offset + 9 > bytes.byteLength) return [];
        const start = Number(view.getBigUint64(offset)) / 10000000;
        const length = view.getUint8(offset + 8);
        offset += 9;
        if (offset + length > bytes.byteLength) return [];
        const label = decoder.decode(new Uint8Array(bytes, offset, length));
        chapters.push({ start, label });
        offset += length;
    }
    return chapters;
}

async function plReadEmbeddedChapters(blob, extension, signal) {
    if (!["mp4", "m4v", "m4a", "mov"].includes(extension)) return [];
    const movie = await plFindMp4Box(blob, 0, blob.size, "moov", signal);
    if (!movie) return [];
    const userData = await plFindMp4Box(blob, movie.start, movie.end, "udta", signal);
    if (!userData) return [];
    const chapters = await plFindMp4Box(blob, userData.start, userData.end, "chpl", signal);
    if (!chapters || chapters.end - chapters.start > 70000) return [];
    return plDecodeMp4Chapters(await blob.slice(chapters.start, chapters.end).arrayBuffer());
}

async function plMediaSample(blob) {
    const chunkSize = Math.min(4096, blob.size);
    const last = blob.size - chunkSize;
    const offsets = [...new Set([0, Math.floor(last / 3), Math.floor(last * 2 / 3), last])];
    const chunks = await Promise.all(offsets.map(async (offset) =>
        new Uint8Array(await blob.slice(offset, offset + chunkSize).arrayBuffer()),
    ));
    let hash = 2166136261;
    for (const chunk of chunks) {
        for (const byte of chunk) hash = Math.imul(hash ^ byte, 16777619);
    }
    // Bound memory to small Blob slices even for a long video.
    return `${blob.size}:${hash >>> 0}`;
}

function plNativeChapterCues(tracks) {
    const available = Array.from(tracks || []).filter((track) => track.kind === "chapters" && track.cues?.length);
    const chapterTrack = available.find((track) => track.mode === "showing") || available[0];
    return Array.from(chapterTrack?.cues || [], (cue) => ({
        start: cue.startTime,
        end: cue.endTime,
        label: cue.getCueAsHTML?.().textContent || cue.text,
    }));
}

function plChapterDestinations(native, embedded, duration) {
    const ordered = (native.length ? native : embedded)
        .filter((cue) => Number.isFinite(cue.start) && cue.start >= 0 && cue.start < duration)
        .sort((a, b) => a.start - b.start);
    return ordered.map((cue, index) => ({
        start: cue.start,
        end: Number.isFinite(cue.end) && cue.end > cue.start ? Math.min(cue.end, duration) :
            (ordered[index + 1]?.start ?? duration),
        label: String(cue.label || "").trim() || plTr("player-chapter-number", "Chapter {n}", { n: index + 1 }),
    }));
}
