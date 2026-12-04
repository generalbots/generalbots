
var vibeZoomLevel = 100;

function vibeVis(id) {
    var all = document.querySelectorAll("#" + id);
    if (all.length <= 1) return all[0] || null;
    var appWin = document.getElementById("window-vibe-canvas");
    if (appWin) {
        var inApp = appWin.querySelector("#" + id);
        if (inApp && inApp.offsetParent !== null) return inApp;
    }
    for (var i = 0; i < all.length; i++) { if (all[i].offsetParent !== null) return all[i]; }
    return all[all.length - 1];
}

function vibeSetZoom(delta) {
    var steps = vibeVis("vibeSteps");
    var design = vibeVis("vibeDesignSurface");
    var generated = vibeVis("vibeGeneratedLayer");
    vibeZoomLevel = Math.min(200, Math.max(40, vibeZoomLevel + (delta * 10)));
    var scale = vibeZoomLevel / 100;
    if (steps) {
        steps.style.transformOrigin = "0 0";
        steps.style.transform = "scale(" + scale + ")";
    }
    if (design) {
        design.style.transformOrigin = "0 0";
        design.style.transform = "scale(" + scale + ")";
    }
    if (generated) {
        generated.style.transformOrigin = "0 0";
        generated.style.transform = "scale(" + scale + ")";
    }
    var labels = document.querySelectorAll("[data-vibe-zoom-label]");
    labels.forEach(function (label) {
        label.textContent = vibeZoomLevel + "%";
    });
}

document.addEventListener("click", function (e) {
    var btn = e.target.closest("[data-vibe-zoom]");
    if (!btn) return;
    vibeSetZoom(parseInt(btn.getAttribute("data-vibe-zoom"), 10) || 0);
});
