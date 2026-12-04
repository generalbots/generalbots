"use strict";

(function () {
  function degrade(img) {
    if (!img || img.getAttribute("data-gb-img-fallback") === "done") return;
    img.setAttribute("data-gb-img-fallback", "done");
    var src = img.getAttribute("src") || "";
    var label = img.getAttribute("alt") || "Image";
    var note = document.createElement("span");
    note.className = "gb-image-fallback";
    var unavailable = (typeof gbT === "function") ? gbT("chat-image-unavailable", "image unavailable") : "image unavailable";
    var openLabel = (typeof gbT === "function") ? gbT("chat-open", "Open") : "Open";
    note.textContent = label + " — " + unavailable;
    if (/^https?:\/\//i.test(src) || src.charAt(0) === "/") {
      var link = document.createElement("a");
      link.href = src;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      link.textContent = openLabel;
      note.appendChild(document.createTextNode(" "));
      note.appendChild(link);
    }
    if (img.parentNode) img.parentNode.replaceChild(note, img);
  }

  document.addEventListener(
    "error",
    function (event) {
      var target = event.target;
      if (!target || target.tagName !== "IMG") return;
      if (target.closest && !target.closest("#messages")) return;
      degrade(target);
    },
    true
  );

  window.GBGuardBotImages = function (root) {
    if (!root || !root.querySelectorAll) return;
    var images = root.querySelectorAll("img");
    for (var i = 0; i < images.length; i++) {
      if (images[i].complete && images[i].naturalWidth === 0) degrade(images[i]);
    }
  };
})();
