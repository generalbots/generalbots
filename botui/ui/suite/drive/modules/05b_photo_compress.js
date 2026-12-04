"use strict";

var GBC_IMAGE_MIN_BYTES = 2 * 1024 * 1024;
var GBC_IMAGE_MAX_EDGE = 2048;
var GBC_IMAGE_QUALITY = 0.82;

function gbcIsCompressibleImage(file) {
    if (!file || !file.type || file.type.indexOf("image/") !== 0) return false;
    if (file.type === "image/gif" || file.type === "image/svg+xml") return false;
    return file.size > GBC_IMAGE_MIN_BYTES;
}

function gbcCompressedName(name, mime) {
    var ext = mime === "image/webp" ? ".webp" : (mime === "image/png" ? ".png" : ".jpg");
    var stem = String(name || "photo").replace(/\.[^./\\]+$/, "");
    return stem + ext;
}

function gbcEncodeCanvas(canvas, file) {
    var mime = file.type === "image/png" ? "image/webp" : "image/jpeg";
    return new Promise(function (resolve) {
        canvas.toBlob(function (blob) {
            if (!blob || blob.size >= file.size) {
                resolve(file);
                return;
            }
            resolve(new File([blob], gbcCompressedName(file.name, blob.type), {
                type: blob.type,
                lastModified: file.lastModified,
            }));
        }, mime, GBC_IMAGE_QUALITY);
    });
}

async function gbcCompressImage(file) {
    var bitmap;
    try {
        bitmap = await createImageBitmap(file);
    } catch (err) {
        if (window.gbLogError) gbLogError(err, "gbcCompressImage");
        else console.error("gbcCompressImage", err);
        return file;
    }
    try {
        var scale = Math.min(1, GBC_IMAGE_MAX_EDGE / Math.max(bitmap.width, bitmap.height));
        var canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(bitmap.width * scale));
        canvas.height = Math.max(1, Math.round(bitmap.height * scale));
        var ctx = canvas.getContext("2d");
        if (!ctx) return file;
        ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
        return await gbcEncodeCanvas(canvas, file);
    } catch (err) {
        if (window.gbLogError) gbLogError(err, "gbcCompressImage");
        else console.error("gbcCompressImage", err);
        return file;
    } finally {
        if (bitmap && typeof bitmap.close === "function") bitmap.close();
    }
}

function gbcPrepareUploadFile(file) {
    if (!gbcIsCompressibleImage(file)) return Promise.resolve(file);
    return gbcCompressImage(file);
}
