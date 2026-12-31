if (typeof importScripts === "function") {
  importScripts("free-providers.js", "llm-router.js", "office/00_core.js", "office/background.js");
}

const DEFAULT_CONFIG = {
  serverUrl: "https://api.generalbots.com",
  gbServerUrl: "https://api.pragmatismo.com.br",
  enableProcessing: true,
  hideContacts: false,
  autoMode: false,
  grammarCorrection: true,
  whatsappNumber: "",
  authToken: "",
  instanceId: "",
  llmRouterEnabled: true,
  llmRouterServerUrl: "",
  storeOriginals: false,
  officeAssistantEnabled: true,
  officeDocsEnabled: true,
  officeSheetsEnabled: true,
  officeSlidesEnabled: true,
  officeTargetLanguage: "English",
};

chrome.runtime.onInstalled.addListener(async (details) => {
  console.log("General Bots: Extension installed/updated", details.reason);

  const existing = await chrome.storage.sync.get(DEFAULT_CONFIG);
  await chrome.storage.sync.set({ ...DEFAULT_CONFIG, ...existing });

  if (chrome.contextMenus?.removeAll) {
    chrome.contextMenus.removeAll(() => registerOfficeContextMenus());
  } else {
    registerOfficeContextMenus();
  }
});

function i18nMessage(key, fallback) {
  if (typeof chrome === "undefined" || !chrome.i18n ||
      typeof chrome.i18n.getMessage !== "function") {
    return fallback;
  }
  try {
    return chrome.i18n.getMessage(key) || fallback;
  } catch {
    return fallback;
  }
}

function registerOfficeContextMenus() {
  chrome.contextMenus?.create({
    id: "gb-correct-grammar",
    title: i18nMessage("contextMenuCorrectGrammar", "Correct Grammar with AI"),
    contexts: ["selection"],
  });

  chrome.contextMenus?.create({
    id: "gb-translate",
    title: i18nMessage("contextMenuTranslate", "Translate with AI"),
    contexts: ["selection"],
  });
}

chrome.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (
    changeInfo.status === "complete" &&
    tab.url?.includes("web.whatsapp.com")
  ) {
    console.log("General Bots: WhatsApp Web detected, initializing...");

    chrome.tabs.sendMessage(tabId, { action: "tabReady" }).catch(() => {});

    checkAutoAuth(tabId);
  }
});

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  console.log("General Bots: Received message", message.action);

  switch (message.action) {
    case "processText":
      handleProcessText(message.text, message.options)
        .then(sendResponse)
        .catch((err) => sendResponse({ error: err.message }));
      return true;

    case "correctGrammar":
      handleGrammarCorrection(message.text)
        .then(sendResponse)
        .catch((err) => sendResponse({ error: err.message }));
      return true;

    case "getAuthStatus":
      getAuthStatus()
        .then(sendResponse)
        .catch((err) => sendResponse({ error: err.message }));
      return true;

    case "generateAutoReply":
      handleAutoReply(message.context, message.lastMessages)
        .then(sendResponse)
        .catch((err) => sendResponse({ error: err.message }));
      return true;

    case "getSettings":
      chrome.storage.sync.get(DEFAULT_CONFIG).then(sendResponse);
      return true;

    case "saveSettings":
      chrome.storage.sync.set(message.settings).then(() => {
        broadcastSettingsUpdate(message.settings);
        sendResponse({ success: true });
      });
      return true;

    case "showNotification":
      showNotification(message.title, message.message, message.type);
      sendResponse({ success: true });
      return false;

    case "officeTransform": {
      if (!globalThis.GBOffice || !globalThis.GBOfficeBackground) {
        sendResponse({ success: false, error: "unsupported_app" });
        return false;
      }
      const invalid = globalThis.GBOffice.validateIncoming(message);
      if (invalid) {
        sendResponse({ success: false, error: invalid });
        return false;
      }
      const tabUrl = sender?.tab?.url || "";
      const tabApp = globalThis.GBOffice.detectApp(tabUrl);
      if (tabApp && tabApp !== message.app) {
        sendResponse({ success: false, error: "unsupported_app" });
        return false;
      }
      const tabId = Number.isInteger(sender?.tab?.id) ? sender.tab.id : undefined;
      globalThis.GBOfficeBackground.handleOfficeTransform(
        message.app,
        message.actionId,
        message.context,
        { targetLanguage: message.targetLanguage },
        tabUrl,
        DEFAULT_CONFIG,
        tabId,
      )
        .then(sendResponse)
        .catch(() => sendResponse({ success: false, error: "network_error" }));
      return true;
    }

    case "officeEnsureProvider": {
      if (!globalThis.GBOfficeBackground ||
          !globalThis.GBOfficeBackground.injectSuiteProvider) {
        sendResponse({ success: false });
        return false;
      }
      const tabId = Number.isInteger(sender?.tab?.id) ? sender.tab.id : -1;
      const tabUrl = sender?.tab?.url || "";
      globalThis.GBOfficeBackground.injectSuiteProvider(
        tabId,
        tabUrl,
        typeof message.app === "string" ? message.app : null,
      )
        .then((success) => sendResponse({ success: Boolean(success) }))
        .catch(() => sendResponse({ success: false }));
      return true;
    }
  }

  return false;
});

chrome.contextMenus?.onClicked.addListener(async (info, tab) => {
  if (!info.selectionText) return;

  const officeApp = globalThis.GBOffice
    ? globalThis.GBOffice.detectApp(tab?.url || "")
    : null;
  const officeReady = Boolean(officeApp && globalThis.GBOfficeBackground);

  switch (info.menuItemId) {
    case "gb-correct-grammar": {
      if (officeReady) {
        await globalThis.GBOfficeBackground.handleOfficeContextMenu(
          info, tab, officeApp, "grammar", DEFAULT_CONFIG, showNotification
        );
        break;
      }
      const corrected = await handleGrammarCorrection(info.selectionText);
      if (corrected.processedText && tab?.id) {
        chrome.tabs.sendMessage(tab.id, {
          action: "replaceSelection",
          text: corrected.processedText,
        });
      }
      break;
    }

    case "gb-translate": {
      if (officeReady) {
        await globalThis.GBOfficeBackground.handleOfficeContextMenu(
          info, tab, officeApp, "translate", DEFAULT_CONFIG, showNotification
        );
      } else {
        showNotification(
          i18nMessage("contextMenuTranslate", "Translate with AI"),
          i18nMessage(
            "contextMenuTranslateUnsupported",
            "Select text in Docs, Sheets or Slides to use this action.",
          ),
        );
      }
      break;
    }
  }
});

async function handleProcessText(text, options = {}) {
  const settings = await chrome.storage.sync.get(DEFAULT_CONFIG);

  if (!settings.enableProcessing) {
    return { processedText: text, changed: false };
  }

  try {
    const response = await fetch(`${settings.serverUrl}/api/v1/llm/process`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${settings.authToken}`,
      },
      body: JSON.stringify({
        text,
        instanceId: settings.instanceId,
        options: {
          grammarCorrection: settings.grammarCorrection,
          ...options,
        },
      }),
    });

    if (!response.ok) {
      throw new Error(`Server error: ${response.status}`);
    }

    const data = await response.json();
    return {
      processedText: data.processedText || text,
      changed: data.processedText !== text,
      corrections: data.corrections || [],
    };
  } catch (error) {
    console.error("General Bots: Process text error", error);
    return { processedText: text, changed: false, error: error.message };
  }
}

async function handleGrammarCorrection(text) {
  const settings = await chrome.storage.sync.get(DEFAULT_CONFIG);

  try {
    const response = await fetch(`${settings.serverUrl}/api/v1/llm/grammar`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${settings.authToken}`,
      },
      body: JSON.stringify({
        text,
        instanceId: settings.instanceId,
        language: "auto",
      }),
    });

    if (!response.ok) {
      throw new Error(`Server error: ${response.status}`);
    }

    const data = await response.json();
    return {
      processedText: data.correctedText || text,
      original: text,
      corrections: data.corrections || [],
      language: data.detectedLanguage,
    };
  } catch (error) {
    console.error("General Bots: Grammar correction error", error);
    return { processedText: text, error: error.message };
  }
}

async function handleAutoReply(context, lastMessages = []) {
  const settings = await chrome.storage.sync.get(DEFAULT_CONFIG);

  if (!settings.autoMode) {
    return { reply: null, autoModeDisabled: true };
  }

  try {
    const response = await fetch(
      `${settings.serverUrl}/api/v1/llm/auto-reply`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${settings.authToken}`,
        },
        body: JSON.stringify({
          context,
          lastMessages,
          instanceId: settings.instanceId,
          whatsappNumber: settings.whatsappNumber,
        }),
      },
    );

    if (!response.ok) {
      throw new Error(`Server error: ${response.status}`);
    }

    const data = await response.json();
    return {
      reply: data.suggestedReply,
      confidence: data.confidence,
      autoSend: data.autoSend && settings.autoMode,
    };
  } catch (error) {
    console.error("General Bots: Auto-reply error", error);
    return { reply: null, error: error.message };
  }
}

async function getAuthStatus() {
  const settings = await chrome.storage.sync.get([
    "authToken",
    "whatsappNumber",
    "instanceId",
  ]);

  if (!settings.authToken) {
    return { authenticated: false };
  }

  return {
    authenticated: true,
    whatsappNumber: settings.whatsappNumber,
    instanceId: settings.instanceId,
  };
}

async function checkAutoAuth(tabId) {
  const settings = await chrome.storage.sync.get([
    "authenticated",
    "autoMode",
    "whatsappNumber",
  ]);

  if (settings.authenticated && settings.autoMode) {
    setTimeout(() => {
      chrome.tabs
        .sendMessage(tabId, {
          action: "enableAutoMode",
          whatsappNumber: settings.whatsappNumber,
        })
        .catch(() => {});
    }, 2000);
  }
}

async function broadcastSettingsUpdate(settings) {
  const tabs = await chrome.tabs.query({ url: "https://web.whatsapp.com/*" });

  for (const tab of tabs) {
    chrome.tabs
      .sendMessage(tab.id, {
        action: "settingsUpdated",
        settings,
      })
      .catch(() => {});
  }
}

function showNotification(title, message, type = "info") {
  const iconPath = type === "error" ? "icons/icon48.png" : "icons/icon48.png";

  chrome.notifications?.create({
    type: "basic",
    iconUrl: iconPath,
    title: `General Bots - ${title}`,
    message: message,
    priority: type === "error" ? 2 : 1,
  });
}

chrome.alarms?.create("checkAuth", { periodInMinutes: 30 });

chrome.alarms?.onAlarm.addListener(async (alarm) => {
  if (alarm.name === "checkAuth") {
    const status = await getAuthStatus();
    if (!status.authenticated) {
      console.log("General Bots: Auth token expired or invalid");
    }
  }
});

console.log("General Bots: Background service worker initialized");
if (globalThis.GBOfficeBackground &&
    typeof globalThis.GBOfficeBackground.installSuiteProviderInjection === "function") {
  globalThis.GBOfficeBackground.installSuiteProviderInjection();
}
if (globalThis.LLMRouter) globalThis.LLMRouter.init();
