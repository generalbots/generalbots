"use strict";

window.CampStudio = window.CampStudio || {};

function previewT(key, fallback, params) {
  if (typeof window.campaignsT === "function") return window.campaignsT(key, fallback, params);
  var text = fallback;
  Object.keys(params || {}).forEach(function (name) {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

window.CampStudio.preview = {
  presets: {
    email: { desktop: { width: 600 }, mobile: { width: 320 } },
    whatsapp: { width: 375, minHeight: 300 },
    instagram: { width: 320, height: 400, ratio: "4:5" },
    facebook: { width: 340, height: 190, ratio: "16:9" },
    sms: { width: 360, minHeight: 120 },
    multi: { width: 600, minHeight: 300 },
  },

  plainText: function (html) {
    var div = document.createElement("div");
    div.innerHTML = html || "";
    return div.textContent || "";
  },

  render: function () {
    var frame = document.getElementById("studio-preview-frame");
    if (!frame) return;
    var st = window.CampStudio.state;
    var html = st.content || "";
    switch (st.channel) {
      case "whatsapp": this.renderWhatsApp(frame, html); break;
      case "instagram": this.renderInstagram(frame, html); break;
      case "facebook": this.renderFacebook(frame, html); break;
      case "sms": this.renderSms(frame, html); break;
      default: this.renderEmail(frame, html, st.device); break;
    }
  },

  container: function (width, minHeight, extraClass) {
    var el = document.createElement("div");
    el.className = "studio-device " + (extraClass || "");
    el.style.width = width + "px";
    if (minHeight) el.style.minHeight = minHeight + "px";
    el.style.margin = "0 auto";
    return el;
  },

  renderEmail: function (frame, html, device) {
    var preset = this.presets.email[device] || this.presets.email.desktop;
    var el = this.container(preset.width, 300, "studio-device-email");
    var subject = document.getElementById("campaign-subject");
    var subjectText = subject && subject.value.trim()
      ? subject.value.trim()
      : previewT("campaigns-preview-subject-empty", "Subject not set");
    var header = '<div style="background:#e2e8f0;color:#475569;font-size:11px;padding:6px 10px;font-family:sans-serif;" class="studio-email-address">no-reply@generalbots.org</div>' +
      '<div style="padding:8px 16px;font-family:sans-serif;font-size:13px;font-weight:600;border-bottom:1px solid #e2e8f0;">' +
      escapeHtml(subjectText) + "</div>";
    var body = '<div style="padding:16px;font-family:sans-serif;">' +
      (html || '<p style="color:#94a3b8;">' +
        escapeHtml(previewT("campaigns-preview-message-empty", "Your message will appear here")) +
        "</p>") + "</div>";
    el.innerHTML = header + body;
    frame.innerHTML = "";
    frame.appendChild(el);
  },

  renderWhatsApp: function (frame, html) {
    var el = this.container(375, 300, "studio-device-whatsapp");
    el.innerHTML =
      '<div class="wa-chat">' +
      '<div class="wa-header">📱 WhatsApp</div>' +
      '<div class="wa-bubble">' +
      (html || '<p style="color:#94a3b8;margin:0;">' +
        escapeHtml(previewT("campaigns-preview-message-empty", "Your message will appear here")) +
        "</p>") +
      '<div class="wa-time">' + gbFormatTime(new Date(), { hour: "2-digit", minute: "2-digit" }) + "</div>" +
      "</div></div>";
    frame.innerHTML = "";
    frame.appendChild(el);
  },

  renderInstagram: function (frame, html) {
    var el = this.container(320, 400, "studio-device-instagram");
    var caption = this.plainText(html) ||
      previewT("campaigns-preview-caption-empty", "Your caption will appear here");
    var img = window.CampStudio.media ? window.CampStudio.media.firstImage("instagram") : null;
    var brand = previewT("campaigns-preview-brand", "@your.brand");
    var imageHtml = img
      ? '<img src="' + img + '" alt="' + escapeHtml(previewT("campaigns-preview-generated-image", "Generated image")) + '" style="width:100%;height:100%;object-fit:cover;">'
      : '📸<br><small>1080×1350</small>';
    el.innerHTML =
      '<div class="ig-post">' +
      '<div class="ig-head"><span class="ig-avatar"></span><span class="ig-user">' + escapeHtml(brand) + '</span></div>' +
      '<div class="ig-image">' + imageHtml + "</div>" +
      '<div class="ig-caption"><span class="ig-user">' + escapeHtml(brand) + '</span> ' + escapeHtml(caption).replace(/\n/g, "<br>") + "</div>" +
      "</div>";
    frame.innerHTML = "";
    frame.appendChild(el);
  },

  renderFacebook: function (frame, html) {
    var el = this.container(340, 260, "studio-device-facebook");
    var text = this.plainText(html) ||
      previewT("campaigns-preview-post-empty", "Your post will appear here");
    var img = window.CampStudio.media ? window.CampStudio.media.firstImage("facebook") : null;
    var page = previewT("campaigns-preview-page", "Your Page");
    var imageHtml = img
      ? '<img src="' + img + '" alt="' + escapeHtml(previewT("campaigns-preview-generated-image", "Generated image")) + '" style="width:100%;height:100%;object-fit:cover;">'
      : '📘<br><small>1200×630</small>';
    el.innerHTML =
      '<div class="fb-post">' +
      '<div class="ig-head"><span class="ig-avatar"></span><span class="ig-user">' + escapeHtml(page) + '</span></div>' +
      '<div class="ig-image">' + imageHtml + "</div>" +
      '<div class="ig-caption">' + escapeHtml(text).replace(/\n/g, "<br>") + "</div>" +
      "</div>";
    frame.innerHTML = "";
    frame.appendChild(el);
  },

  renderSms: function (frame, html) {
    var el = this.container(360, 140, "studio-device-sms");
    var text = this.plainText(html);
    var count = text.length;
    var cls = count > 160 ? "studio-sms-over" : count > 140 ? "studio-sms-warn" : "";
    var counter = count + " / 160 " +
      (count > 160
        ? previewT("campaigns-sms-split", "characters — will be split")
        : previewT("campaigns-sms-chars", "characters"));
    el.innerHTML =
      '<div class="sms-preview">' +
      '<div class="sms-bubble">' + escapeHtml(text ||
        previewT("campaigns-preview-sms-empty", "Your SMS message will appear here")) + "</div>" +
      '<div class="sms-counter ' + cls + '">' + escapeHtml(counter) + "</div>" +
      "</div>";
    frame.innerHTML = "";
    frame.appendChild(el);
  },

  init: function () {
    var self = this;
    window.CampStudio.events.on("content-changed", function () { self.render(); });
    window.CampStudio.events.on("channel-changed", function () { self.render(); });
    window.CampStudio.events.on("device-changed", function () { self.render(); });
    var subject = document.getElementById("campaign-subject");
    if (subject) {
      subject.addEventListener("input", function () {
        self.render();
        window.CampStudio.events.emit("subject-changed", subject.value);
      });
    }
  },
};

function escapeHtml(str) {
  var div = document.createElement("div");
  div.textContent = str;
  return div.innerHTML;
}

window.CampStudio.preview.init();