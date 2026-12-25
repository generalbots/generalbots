"use strict";

/* #4661 — Native image/PDF/video/audio preview adapters. */

function readDrivePreviewText(blob) {
  return new Promise(function (resolve, reject) {
    if (blob && typeof blob.text === "function") {
      blob.text().then(resolve, function () {
        reject(new Error("The file could not be decoded as text."));
      });
      return;
    }
    var reader = new FileReader();
    reader.onload = function () { resolve(String(reader.result || "")); };
    reader.onerror = function () { reject(new Error("The file could not be read.")); };
    reader.readAsText(blob);
  });
}

function showDriveImagePreview(body, blob) {
  var image = drivePreviewElement("img", "gb-preview-image");
  image.alt = "";
  image.addEventListener("error", function () {
    image.remove();
    renderDrivePreviewError(body, "Image could not be displayed",
      "The file may be corrupted or use a format this browser cannot decode. Download it to open it locally.");
  });
  body.appendChild(image);
  image.src = drivePreviewMediaUrl(blob);
}

function showDriveVideoPreview(body, blob) {
  var video = drivePreviewElement("video", "gb-preview-video");
  video.controls = true;
  video.preload = "metadata";
  video.addEventListener("error", function () {
    video.remove();
    renderDrivePreviewError(body, "Video could not be played",
      "This browser cannot decode the file. Download it to watch it locally.");
  });
  body.appendChild(video);
  video.src = drivePreviewMediaUrl(blob);
}

function showDriveAudioPreview(body, blob) {
  var audio = drivePreviewElement("audio", "gb-preview-audio");
  audio.controls = true;
  audio.preload = "metadata";
  audio.addEventListener("error", function () {
    audio.remove();
    renderDrivePreviewError(body, "Audio could not be played",
      "This browser cannot decode the file. Download it to listen to it locally.");
  });
  body.appendChild(audio);
  audio.src = drivePreviewMediaUrl(blob);
}
