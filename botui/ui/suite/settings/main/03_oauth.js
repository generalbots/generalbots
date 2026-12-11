(function (window) {
  "use strict";
  var S = window.__GBSettingsMain;
  var getAuthToken = S.getAuthToken;
  var showToast = S.showToast;

function initOAuthLinking() {
  document.querySelectorAll("[data-oauth-connect]").forEach(function (btn) {
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      var provider = btn.getAttribute("data-oauth-connect");
      var token = getAuthToken();
      if (!S.isAuthenticated()) {
        showToast("Please sign in to link an account", "error");
        return;
      }
      btn.disabled = true;
      var oauthHeaders = {};
      if (token) oauthHeaders.Authorization = "Bearer " + token;
      fetch("/api/oauth/" + provider + "/connect", {
        method: "POST",
        credentials: "same-origin",
        headers: oauthHeaders,
      })
        .then(function (r) {
          return r.json().catch(function () {
            return { error: "OAuth is not configured" };
          });
        })
        .then(function (data) {
          if (data.redirect_url) {
            window.location.href = data.redirect_url;
          } else {
            showToast(data.error || "Failed to start OAuth flow", "error");
            btn.disabled = false;
          }
        })
        .catch(function (err) {
          showToast("OAuth request failed: " + err.message, "error");
          btn.disabled = false;
        });
    });
  });

  var accountsEl = document.getElementById("oauth-accounts-fragment");
  if (accountsEl && !accountsEl.getAttribute("data-loaded")) {
    accountsEl.setAttribute("data-loaded", "true");
    loadOAuthAccounts(accountsEl);
  }
}

function loadOAuthAccounts(container) {
  var token = getAuthToken();
  if (!S.isAuthenticated()) return;
  var headers = {};
  if (token) headers.Authorization = "Bearer " + token;
  fetch("/api/oauth/accounts", {
    credentials: "same-origin",
    headers: headers,
  })
    .then(function (r) {
      return r.text();
    })
    .then(function (html) {
      if (container) container.innerHTML = html;
    })
    .catch(function (err) {
      console.warn("Failed to load OAuth accounts:", err);
    });
}

  S.initOAuthLinking = initOAuthLinking;
  S.loadOAuthAccounts = loadOAuthAccounts;
})(window);
