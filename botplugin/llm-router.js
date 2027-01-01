(function () {
  "use strict";

  var KEEPALIVE_MS = 20000;
  var reconnectTimer = null;
  var heartbeatTimer = null;
  var reconnectDelay = 1000;
  var socket = null;
  var queue = Promise.resolve();
  var initialized = false;
  var refreshing = false;
  var status = {
    enabled: false,
    hasProviders: false,
    connected: false,
    linked: false,
    lastError: "",
    lastRequestAt: "",
    requests: 0,
    serverUrl: "",
    activeProviders: [],
    pairedEmail: ""
  };

  function providersList() {
    return globalThis.FreeProviders ? globalThis.FreeProviders.list : [];
  }

  function providerDef(id) {
    return globalThis.FreeProviders ? globalThis.FreeProviders.byId(id) : null;
  }

  function getSettings() {
    return new Promise(function (resolve) {
      chrome.storage.sync.get(
        {
          serverUrl: "https://api.generalbots.com",
          llmRouterServerUrl: "",
          llmRouterEnabled: true,
          authToken: "",
          refreshToken: "",
          authTokenExpiresAt: 0
        },
        resolve
      );
    });
  }

  function loadProviders() {
    return new Promise(function (resolve) {
      chrome.storage.local.get(["llmRouterProviders"], function (result) {
        var raw = result.llmRouterProviders;
        resolve(raw && typeof raw === "object" ? raw : {});
      });
    });
  }

  function saveProviders(providers) {
    return new Promise(function (resolve) {
      chrome.storage.local.set({ llmRouterProviders: providers }, resolve);
    });
  }

  function clearProviders() {
    return new Promise(function (resolve) {
      // Keep an explicit cleared marker so fresh keyless defaults do not
      // repopulate after a deliberate Clear/Disconnect.
      chrome.storage.local.set({ llmRouterProviders: { __cleared: true } }, resolve);
    });
  }

  function updateStatus(patch) {
    Object.keys(patch || {}).forEach(function (key) {
      status[key] = patch[key];
    });
    try {
      chrome.storage.local.set({ llmRouterStatus: status });
    } catch (error) {
      /* storage may be unavailable while the worker is stopping */
    }
  }

  function pick(source, keys) {
    if (!source || typeof source !== "object") return "";
    for (var i = 0; i < keys.length; i++) {
      var value = source[keys[i]];
      if (value !== undefined && value !== null && String(value).trim() !== "") {
        return value;
      }
    }
    return "";
  }

  function normalizeModels(value) {
    if (Array.isArray(value)) {
      return value.map(function (item) {
        if (typeof item === "string") return item.trim();
        if (item && typeof item.id === "string") return item.id.trim();
        return "";
      }).filter(Boolean);
    }
    return String(value || "")
      .split(/[\n,]+/)
      .map(function (item) { return item.trim(); })
      .filter(Boolean);
  }

  function normalizeProviderConfig(def, raw, allowDefault) {
    var present = raw && typeof raw === "object";
    var input = present ? raw : {};
    var fallbackEnabled = allowDefault === true && globalThis.FreeProviders &&
      typeof globalThis.FreeProviders.defaultSelected === "function" &&
      globalThis.FreeProviders.defaultSelected(def);
    return {
      enabled: present ? input.enabled !== false : !!fallbackEnabled,
      credentials: typeof input.credentials === "string" ? input.credentials.trim() : "",
      baseUrl: typeof input.baseUrl === "string" ? input.baseUrl.trim() : "",
      models: normalizeModels(input.models)
    };
  }

  function normalizeKiroCredentials(input) {
    var raw = input;
    if (typeof raw === "string") {
      var text = raw.trim();
      if (!text) throw new Error("Kiro credentials are empty.");
      if (text.charAt(0) === "{") {
        raw = JSON.parse(text);
      } else {
        raw = { refresh_token: text };
      }
    }
    if (!raw || typeof raw !== "object") {
      throw new Error("Paste a JSON object with the Kiro token fields.");
    }
    if (raw.credentials && typeof raw.credentials === "object") raw = raw.credentials;
    if (raw.token && typeof raw.token === "object") raw = raw.token;
    var accessToken = String(pick(raw, ["access_token", "accessToken", "access"]) || "");
    var refreshToken = String(pick(raw, ["refresh_token", "refreshToken", "refresh"]) || "");
    var profileArn = String(pick(raw, ["profile_arn", "profileArn"]) || "");
    var clientId = String(pick(raw, ["client_id", "clientId"]) || "");
    var clientSecret = String(pick(raw, ["client_secret", "clientSecret"]) || "");
    var region = String(pick(raw, ["region", "auth_region", "authRegion"]) || "us-east-1");
    var email = String(pick(raw, ["email", "account_email", "accountEmail"]) || "");
    var authMethod = String(pick(raw, ["auth_method", "authMethod"]) || "");
    if (!authMethod) authMethod = clientId && clientSecret ? "idc" : "social";
    if (!accessToken && !refreshToken) {
      throw new Error("Kiro credentials need an access_token or refresh_token.");
    }
    var expiresRaw = pick(raw, ["expires_at", "expiresAt", "expires"]);
    var expiresAt = 0;
    if (typeof expiresRaw === "number") {
      expiresAt = expiresRaw < 100000000000 ? expiresRaw * 1000 : expiresRaw;
    } else if (expiresRaw) {
      var parsed = Date.parse(String(expiresRaw));
      if (!isNaN(parsed)) expiresAt = parsed;
    }
    if (!expiresAt) expiresAt = accessToken ? Date.now() + 50 * 60 * 1000 : 0;
    return {
      authMethod: authMethod,
      accessToken: accessToken,
      refreshToken: refreshToken,
      profileArn: profileArn,
      clientId: clientId,
      clientSecret: clientSecret,
      region: region,
      email: email,
      expiresAt: expiresAt,
      endpoint: String(pick(raw, ["endpoint", "api_endpoint", "apiEndpoint"]) || ""),
      refreshEndpoint: String(pick(raw, ["refresh_endpoint", "refreshEndpoint"]) || "")
    };
  }

  function providerActive(def, cfg) {
    if (!cfg || def.kind === undefined) return false;
    if (cfg.enabled === false) return false;
    if (def.kind === "kiro") return !!String(cfg.credentials || "").trim();
    var base = String(cfg.baseUrl || def.baseUrl || "").trim();
    if (!base) return false;
    if (def.requiresKey && !String(cfg.credentials || "").trim()) return false;
    return true;
  }

  function activeProviderEntries(providers) {
    var out = [];
    var cleared = !!(providers && providers.__cleared === true);
    providersList().forEach(function (def) {
      var cfg = normalizeProviderConfig(def, providers ? providers[def.id] : undefined, !cleared);
      if (providerActive(def, cfg)) out.push({ def: def, cfg: cfg });
    });
    return out;
  }

  function announcedModels(providers) {
    var out = [{ id: "auto", label: "Auto (first free provider)" }];
    var seen = { auto: true };
    activeProviderEntries(providers).forEach(function (entry) {
      var def = entry.def;
      var known = entry.cfg.models.length
        ? entry.cfg.models.map(function (id) { return { id: id, label: id }; })
        : def.defaultModels;
      known.forEach(function (item) {
        var fullId = def.id + "/" + item.id;
        if (seen[fullId]) return;
        seen[fullId] = true;
        out.push({ id: fullId, label: def.label + " \u00B7 " + (item.label || item.id) });
      });
    });
    return out;
  }

  function kiroModelId(model) {
    var value = String(model || "").toLowerCase().trim();
    if (!value || value === "auto" || value === "default") return "auto";
    if (value.indexOf("opus") >= 0) return "claude-opus-5";
    if (value.indexOf("haiku") >= 0) return "claude-haiku-4-5";
    if (value.indexOf("sonnet-4-5") >= 0 || value.indexOf("sonnet-4.5") >= 0) {
      return "claude-sonnet-4-5";
    }
    if (value.indexOf("sonnet") >= 0) return "claude-sonnet-4-6";
    if (value.indexOf("glm") >= 0) return "GLM-5";
    if (value.indexOf("deepseek") >= 0) return "DeepSeek-V3.2";
    if (value.indexOf("qwen") >= 0) return "Qwen3-Coder-Next";
    if (value.indexOf("minimax") >= 0) return "MiniMax-M2.5";
    return "auto";
  }

  function textOf(content) {
    if (typeof content === "string") return content;
    if (!Array.isArray(content)) return "";
    return content.map(function (part) {
      if (typeof part === "string") return part;
      if (part && typeof part.text === "string") return part.text;
      return "";
    }).filter(Boolean).join("\n");
  }

  function convertTools(tools) {
    if (!Array.isArray(tools)) return [];
    return tools.map(function (tool) {
      var fn = tool && tool.function ? tool.function : tool;
      if (!fn || !fn.name) return null;
      return {
        toolSpecification: {
          name: fn.name,
          description: fn.description || "",
          inputSchema: { json: fn.parameters || {} }
        }
      };
    }).filter(Boolean);
  }

  function buildKiroRequest(messages, modelId, tools, profileArn) {
    var list = Array.isArray(messages) ? messages : [];
    var systemParts = [];
    list.forEach(function (message) {
      if (message && message.role === "system") {
        var part = textOf(message.content);
        if (part) systemParts.push(part);
      }
    });
    var systemText = systemParts.join("\n\n");
    var history = [];
    list.forEach(function (message) {
      if (!message) return;
      var role = message.role || "user";
      var content = textOf(message.content);
      if (role === "system") return;
      if (role === "user") {
        var folded = history.length === 0 && systemText ? systemText + "\n\n" + content : content;
        history.push({
          userInputMessage: { content: folded, modelId: modelId, origin: "AI_EDITOR" }
        });
      } else if (role === "assistant") {
        history.push({ assistantResponseMessage: { content: content } });
      } else if (role === "tool") {
        if (history.length) {
          var last = history[history.length - 1];
          if (last.userInputMessage) {
            last.userInputMessage.content =
              (last.userInputMessage.content || "") + "\n\n[tool result] " + content;
            return;
          }
        }
        history.push({
          userInputMessage: {
            content: "[tool result] " + content,
            modelId: modelId,
            origin: "AI_EDITOR"
          }
        });
      }
    });
    var current = history.pop();
    if (!current) {
      current = {
        userInputMessage: {
          content: systemText || "Hello",
          modelId: modelId,
          origin: "AI_EDITOR"
        }
      };
    }
    var currentUser = current.userInputMessage;
    var specs = convertTools(tools);
    if (specs.length) currentUser.userInputMessageContext = { tools: specs };
    var conversation = {
      conversationId: crypto.randomUUID ? crypto.randomUUID() : String(Date.now()),
      chatTriggerType: "MANUAL",
      agentTaskType: "vibe",
      currentMessage: { userInputMessage: currentUser }
    };
    if (history.length) conversation.history = history;
    var request = { conversationState: conversation, agentMode: "vibe" };
    if (profileArn) request.profileArn = profileArn;
    return request;
  }

  function findJsonEnd(text, start) {
    var depth = 0;
    var inString = false;
    var escape = false;
    for (var i = start; i < text.length; i++) {
      var ch = text.charAt(i);
      if (escape) { escape = false; continue; }
      if (inString) {
        if (ch === "\\") escape = true;
        else if (ch === '"') inString = false;
        continue;
      }
      if (ch === '"') inString = true;
      else if (ch === "{") depth++;
      else if (ch === "}") {
        depth--;
        if (depth === 0) return i;
      }
    }
    return -1;
  }

  function extractError(body) {
    try {
      var parsed = JSON.parse(body);
      var message = parsed.message || parsed.Message || parsed.__type ||
        (parsed.error && (parsed.error.message || parsed.error));
      if (message) return typeof message === "string" ? message : JSON.stringify(message);
    } catch (error) {
      /* plain text body */
    }
    return String(body || "").slice(0, 400);
  }

  function sendFrame(payload) {
    if (!socket || socket.readyState !== WebSocket.OPEN) return false;
    try {
      socket.send(JSON.stringify(payload));
      return true;
    } catch (error) {
      return false;
    }
  }

  function sendDelta(requestId, text) {
    if (text) sendFrame({ type: "delta", id: requestId, text: text });
  }

  function sendReasoning(requestId, text) {
    if (text) sendFrame({ type: "reasoning", id: requestId, text: text });
  }

  async function updateKiroSecret(credentials) {
    var providers = await loadProviders();
    providers.kiro = Object.assign({}, normalizeProviderConfig(providerDef("kiro"), providers.kiro, false), {
      credentials: JSON.stringify(credentials)
    });
    await saveProviders(providers);
  }

  async function refreshKiroCredentials(credentials) {
    if (!credentials.refreshToken) {
      throw new Error("The Kiro access token expired and no refresh token is saved. Paste fresh Kiro credentials in Options.");
    }
    var isIdc = credentials.authMethod === "idc";
    if (isIdc && (!credentials.clientId || !credentials.clientSecret)) {
      throw new Error("Builder ID refresh needs client_id and client_secret in the Kiro credentials JSON.");
    }
    var region = credentials.region || "us-east-1";
    var url = credentials.refreshEndpoint ||
      (isIdc
        ? "https://oidc." + region + ".amazonaws.com/token"
        : "https://prod." + region + ".auth.desktop.kiro.dev/refreshToken");
    var init;
    if (isIdc) {
      var form = new URLSearchParams();
      form.set("grant_type", "refresh_token");
      form.set("client_id", credentials.clientId);
      form.set("client_secret", credentials.clientSecret);
      form.set("refresh_token", credentials.refreshToken);
      init = {
        method: "POST",
        headers: {
          "Content-Type": "application/x-www-form-urlencoded",
          Accept: "application/json"
        },
        body: form.toString()
      };
    } else {
      init = {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify({ refreshToken: credentials.refreshToken })
      };
    }
    var response = await fetch(url, init);
    var text = await response.text();
    if (!response.ok) {
      throw new Error("Kiro token refresh failed (" + response.status + "): " + text.slice(0, 200));
    }
    var data;
    try {
      data = JSON.parse(text);
    } catch (error) {
      throw new Error("Kiro token refresh returned invalid JSON.");
    }
    var next = Object.assign({}, credentials, {
      accessToken: data.accessToken || data.access_token || credentials.accessToken,
      refreshToken: data.refreshToken || data.refresh_token || credentials.refreshToken,
      expiresAt: Date.now() + ((data.expiresIn || data.expires_in || 3600) * 1000),
      profileArn: data.profileArn || data.profile_arn || credentials.profileArn
    });
    await updateKiroSecret(next);
    return next;
  }

  async function ensureKiroAccessToken(credentials) {
    if (credentials.accessToken && credentials.expiresAt &&
        Date.now() < credentials.expiresAt - 60000) {
      return credentials;
    }
    if (!credentials.refreshToken) {
      if (credentials.accessToken) return credentials;
      throw new Error("Save your Kiro credentials in the extension Options.");
    }
    return refreshKiroCredentials(credentials);
  }

  async function parseKiroStream(response, requestId) {
    var reader = response.body.getReader();
    var decoder = new TextDecoder();
    var buffer = "";
    var patterns = [
      '{"content":', '{"name":', '{"input":', '{"stop":',
      '{"contextUsagePercentage":', '{"followupPrompt":', '{"usage":',
      '{"toolUseId":', '{"unit":', '{"error":', '{"Error":'
    ];
    function drain() {
      for (;;) {
        var earliest = -1;
        for (var i = 0; i < patterns.length; i++) {
          var idx = buffer.indexOf(patterns[i]);
          if (idx >= 0 && (earliest < 0 || idx < earliest)) earliest = idx;
        }
        if (earliest < 0) return;
        var end = findJsonEnd(buffer, earliest);
        if (end < 0) return;
        var raw = buffer.slice(earliest, end + 1);
        buffer = buffer.slice(end + 1);
        var parsed;
        try { parsed = JSON.parse(raw); } catch (error) { continue; }
        if (typeof parsed.content === "string" && parsed.content.length) {
          sendDelta(requestId, parsed.content);
        } else if (parsed.toolUseId) {
          if (parsed.name && parsed.input !== undefined) {
            var args = typeof parsed.input === "string" ? parsed.input : JSON.stringify(parsed.input);
            sendFrame({ type: "tool_call", id: requestId, name: parsed.name, arguments: args });
          }
        } else if (parsed.error || parsed.Error) {
          var errValue = parsed.error || parsed.Error;
          throw new Error("Kiro stream error: " + (typeof errValue === "string" ? errValue : JSON.stringify(errValue)));
        }
      }
    }
    for (;;) {
      var read = await reader.read();
      if (read.value) {
        buffer += decoder.decode(read.value, { stream: !read.done });
        drain();
      }
      if (read.done) {
        buffer += decoder.decode();
        drain();
        break;
      }
    }
  }

  async function callKiro(cfg, frame, model, def) {
    var credentials = normalizeKiroCredentials(cfg.credentials);
    credentials = await ensureKiroAccessToken(credentials);
    var modelId = kiroModelId(model);
    var region = credentials.region || "us-east-1";
    var profileArn = credentials.authMethod === "idc" ? "" : credentials.profileArn;
    var requestBody = buildKiroRequest(frame.messages || [], modelId, frame.tools || [], profileArn);
    var base = credentials.endpoint || cfg.baseUrl || def.baseUrl || ("https://q." + region + ".amazonaws.com");
    var endpoint = base.replace(/\/+$/, "");
    if (endpoint.indexOf("/generateAssistantResponse") < 0) endpoint += "/generateAssistantResponse";
    async function attempt(token) {
      var ua = "aws-sdk-js/1.0.34 ua/2.1 os/other lang/js md/nodejs#22.22.0 api/codewhispererstreaming#1.0.34 m/E KiroIDE-1.0.0-" +
        (crypto.randomUUID ? crypto.randomUUID().replace(/-/g, "") : String(Date.now()));
      var response = await fetch(endpoint, {
        method: "POST",
        headers: {
          "Content-Type": "application/x-amz-json-1.0",
          Accept: "application/vnd.amazon.eventstream",
          Authorization: "Bearer " + token,
          "X-Amz-Target": "AmazonCodeWhispererStreamingService.GenerateAssistantResponse",
          "x-amzn-codewhisperer-optout": "true",
          "amz-sdk-invocation-id": crypto.randomUUID ? crypto.randomUUID() : String(Date.now()),
          "amz-sdk-request": "attempt=1; max=1",
          "x-amzn-kiro-agent-mode": "vibe",
          "x-amz-user-agent": ua,
          "User-Agent": ua
        },
        body: JSON.stringify(requestBody)
      });
      if (!response.ok) {
        var text = await response.text().catch(function () { return ""; });
        var error = new Error("Kiro API error (" + response.status + "): " + extractError(text));
        error.status = response.status;
        error.body = text;
        throw error;
      }
      await parseKiroStream(response, frame.id);
    }
    var refreshed = false;
    var capacityRetries = 0;
    for (;;) {
      try {
        await attempt(credentials.accessToken);
        return;
      } catch (error) {
        if ((error.status === 401 || error.status === 403) && !refreshed && credentials.refreshToken) {
          refreshed = true;
          credentials = normalizeKiroCredentials(await refreshKiroCredentials(credentials));
          continue;
        }
        if (error.body && error.body.indexOf("INSUFFICIENT_MODEL_CAPACITY") >= 0 && capacityRetries < 2) {
          capacityRetries++;
          await new Promise(function (resolve) {
            setTimeout(resolve, 800 * Math.pow(2, capacityRetries - 1));
          });
          continue;
        }
        throw error;
      }
    }
  }

  function emitOpenAiChoice(requestId, choice, toolAcc) {
    if (!choice) return;
    var delta = choice.delta || choice.message || choice;
    var content = textOf(delta.content);
    if (content) sendDelta(requestId, content);
    var reasoning = delta.reasoning_content || delta.reasoning;
    if (typeof reasoning === "string" && reasoning) sendReasoning(requestId, reasoning);
    if (Array.isArray(delta.tool_calls)) {
      delta.tool_calls.forEach(function (tool, position) {
        var fn = tool && tool.function ? tool.function : tool;
        if (!fn) return;
        var index = tool && typeof tool.index === "number" ? tool.index : position;
        if (toolAcc) {
          var entry = toolAcc[index] || (toolAcc[index] = { name: "", arguments: "" });
          if (fn.name) entry.name = fn.name;
          if (fn.arguments !== undefined) {
            entry.arguments += typeof fn.arguments === "string" ? fn.arguments : JSON.stringify(fn.arguments);
          }
        } else if (fn.name) {
          sendFrame({
            type: "tool_call",
            id: requestId,
            name: fn.name,
            arguments: typeof fn.arguments === "string" ? fn.arguments : JSON.stringify(fn.arguments || {})
          });
        }
      });
    }
  }

  function flushToolAcc(requestId, toolAcc) {
    Object.keys(toolAcc || {}).forEach(function (key) {
      var entry = toolAcc[key];
      if (entry && entry.name) {
        sendFrame({
          type: "tool_call",
          id: requestId,
          name: entry.name,
          arguments: entry.arguments || "{}"
        });
      }
    });
  }

  async function parseOpenAiSse(response, requestId) {
    var reader = response.body.getReader();
    var decoder = new TextDecoder();
    var buffer = "";
    var toolAcc = {};
    function handleLine(line) {
      var trimmed = line.trim();
      if (!trimmed || trimmed.charAt(0) === ":") return;
      if (trimmed.indexOf("data:") !== 0) return;
      var payload = trimmed.slice(5).trim();
      if (!payload || payload === "[DONE]") return;
      var parsed;
      try { parsed = JSON.parse(payload); } catch (error) { return; }
      if (parsed.error) {
        var err = parsed.error;
        throw new Error(typeof err === "string" ? err : (err.message || JSON.stringify(err)));
      }
      var choices = parsed.choices || [];
      choices.forEach(function (choice) { emitOpenAiChoice(requestId, choice, toolAcc); });
    }
    for (;;) {
      var read = await reader.read();
      if (read.value) buffer += decoder.decode(read.value, { stream: !read.done });
      if (read.done) buffer += decoder.decode();
      var nl;
      while ((nl = buffer.indexOf("\n")) >= 0) {
        var line = buffer.slice(0, nl);
        buffer = buffer.slice(nl + 1);
        handleLine(line);
      }
      if (read.done) {
        if (buffer.trim()) handleLine(buffer);
        flushToolAcc(requestId, toolAcc);
        break;
      }
    }
  }

  async function callOpenAi(def, cfg, frame, model) {
    var base = String(cfg.baseUrl || def.baseUrl || "").trim();
    if (!base) throw new Error(def.label + " needs a base URL.");
    var endpoint = base.replace(/\/+$/, "");
    if (endpoint.indexOf("/chat/completions") < 0) endpoint += "/chat/completions";
    var headers = {
      "Content-Type": "application/json",
      Accept: "text/event-stream, application/json"
    };
    var key = String(cfg.credentials || "").trim();
    if (key) headers.Authorization = "Bearer " + key;
    else if (def.keylessAuth) headers.Authorization = def.keylessAuth;
    var body = {
      model: model,
      messages: Array.isArray(frame.messages) ? frame.messages : [],
      stream: true
    };
    if (Array.isArray(frame.tools) && frame.tools.length) body.tools = frame.tools;
    var response = await fetch(endpoint, {
      method: "POST",
      headers: headers,
      body: JSON.stringify(body)
    });
    if (!response.ok) {
      var text = await response.text().catch(function () { return ""; });
      var error = new Error(def.label + " API error (" + response.status + "): " + extractError(text));
      error.status = response.status;
      error.body = text;
      throw error;
    }
    var contentType = response.headers && response.headers.get
      ? String(response.headers.get("content-type") || "")
      : "";
    if (contentType.indexOf("application/json") >= 0 && !contentType.includes("event-stream")) {
      var data = await response.json();
      (data.choices || []).forEach(function (choice) { emitOpenAiChoice(frame.id, choice); });
      if (data.error) throw new Error(typeof data.error === "string" ? data.error : (data.error.message || JSON.stringify(data.error)));
      return;
    }
    await parseOpenAiSse(response, frame.id);
  }

  function resolveTarget(providers, requestedModel) {
    var active = activeProviderEntries(providers);
    if (!active.length) {
      throw new Error("No free AI provider is enabled and configured in the extension Options.");
    }
    var raw = String(requestedModel || "auto").trim() || "auto";
    if (raw === "auto" || raw === "free/auto" || raw === "default") {
      var first = null;
      for (var i = 0; i < active.length; i++) {
        if (active[i].cfg.models.length || active[i].def.defaultModels.length) {
          first = active[i];
          break;
        }
      }
      if (!first) first = active[0];
      var defaultModel = first.cfg.models.length
        ? first.cfg.models[0]
        : (first.def.defaultModels[0] ? first.def.defaultModels[0].id : "auto");
      return { entry: first, model: defaultModel };
    }
    var slash = raw.indexOf("/");
    if (slash > 0) {
      var providerId = raw.slice(0, slash);
      var model = raw.slice(slash + 1);
      for (var i = 0; i < active.length; i++) {
        if (active[i].def.id === providerId) {
          return { entry: active[i], model: model || "auto" };
        }
      }
      if (providerDef(providerId)) {
        throw new Error(providerDef(providerId).label + " is not enabled and configured in the extension Options.");
      }
    }
    var fallback = active[0];
    return { entry: fallback, model: raw };
  }

  async function callProvider(frame) {
    var providers = await loadProviders();
    var target = resolveTarget(providers, frame.model);
    var def = target.entry.def;
    var cfg = target.entry.cfg;
    if (def.kind === "kiro") {
      await callKiro(cfg, frame, target.model, def);
    } else {
      await callOpenAi(def, cfg, frame, target.model);
    }
  }

  function enqueue(frame) {
    var requestId = frame && frame.id;
    if (!requestId) return;
    queue = queue.then(async function () {
      try {
        await callProvider(frame);
        sendFrame({ type: "done", id: requestId });
        updateStatus({
          lastError: "",
          lastRequestAt: new Date().toISOString(),
          requests: (status.requests || 0) + 1
        });
      } catch (error) {
        var message = error && error.message ? error.message : String(error);
        sendFrame({ type: "error", id: requestId, error: message });
        updateStatus({ lastError: message, lastRequestAt: new Date().toISOString() });
      }
    }).catch(function (error) {
      console.error("General Bots: Free AI router queue error", error);
    });
  }

  function toWebSocketBase(httpUrl) {
    var base = String(httpUrl || "https://api.generalbots.com").trim().replace(/\/+$/, "");
    if (base.indexOf("https://") === 0) return "wss://" + base.slice(8);
    if (base.indexOf("http://") === 0) return "ws://" + base.slice(7);
    if (base.indexOf("wss://") === 0 || base.indexOf("ws://") === 0) return base;
    return "wss://" + base;
  }

  function toHttpBase(rawUrl) {
    var base = String(rawUrl || "https://api.generalbots.com").trim().replace(/\/+$/, "");
    if (base.indexOf("wss://") === 0) return "https://" + base.slice(6);
    if (base.indexOf("ws://") === 0) return "http://" + base.slice(5);
    if (base.indexOf("https://") === 0 || base.indexOf("http://") === 0) return base;
    return "https://" + base;
  }

  async function pairWithServer(code, serverOverride) {
    var settings = await getSettings();
    var server = String(serverOverride || settings.llmRouterServerUrl || settings.serverUrl || "").trim();
    if (!server) throw new Error("Set the General Bots server URL first.");
    var response = await fetch(toHttpBase(server) + "/api/ai-accounts/free/pair", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        // Stateless pairing request: the one-time code is the credential.
        Authorization: "Bearer free-router-pairing"
      },
      body: JSON.stringify({ code: String(code || "").trim() })
    });
    var text = await response.text();
    var data;
    try { data = JSON.parse(text); } catch (error) { data = {}; }
    if (!response.ok) {
      throw new Error(extractError(text) || ("Pairing failed (" + response.status + ")"));
    }
    if (!data.access_token) throw new Error("The server did not return a pairing token.");
    var parsedExpiry = data.expires_at ? Date.parse(data.expires_at) : NaN;
    var expiresIn = Number(data.expires_in || 0);
    var patch = {
      authToken: data.access_token,
      refreshToken: data.refresh_token || "",
      authTokenExpiresAt: isFinite(parsedExpiry) ? parsedExpiry : (expiresIn > 0 ? Date.now() + expiresIn * 1000 : 0),
      authenticated: true,
      authPending: false
    };
    if (serverOverride) patch.llmRouterServerUrl = server;
    await new Promise(function (resolve) { chrome.storage.sync.set(patch, resolve); });
    updateStatus({ pairedEmail: data.email || "", lastError: "" });
    reconnectNow();
    return data;
  }

  async function refreshAuthToken(server, refreshToken) {
    if (!server || !refreshToken) return null;
    var response = await fetch(toHttpBase(server) + "/api/ai-accounts/free/pair/refresh", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        Authorization: "Bearer free-router-refresh"
      },
      body: JSON.stringify({ refresh_token: String(refreshToken) })
    });
    var text = await response.text();
    var data;
    try { data = JSON.parse(text); } catch (error) { data = {}; }
    if (!response.ok) {
      throw new Error(extractError(text) || ("Token refresh failed (" + response.status + ")"));
    }
    if (!data.access_token) throw new Error("The server did not return a refreshed pairing token.");
    var parsedExpiry = data.expires_at ? Date.parse(data.expires_at) : NaN;
    var expiresIn = Number(data.expires_in || 0);
    var patch = {
      authToken: data.access_token,
      refreshToken: data.refresh_token || refreshToken,
      authTokenExpiresAt: isFinite(parsedExpiry) ? parsedExpiry : (expiresIn > 0 ? Date.now() + expiresIn * 1000 : 0)
    };
    refreshing = true;
    try {
      await new Promise(function (resolve) { chrome.storage.sync.set(patch, resolve); });
    } finally {
      refreshing = false;
    }
    return patch.authToken;
  }

  function clearTimers() {
    if (heartbeatTimer) {
      clearInterval(heartbeatTimer);
      heartbeatTimer = null;
    }
  }

  function scheduleReconnect(delay) {
    if (reconnectTimer) clearTimeout(reconnectTimer);
    var wait = typeof delay === "number" ? delay : reconnectDelay;
    reconnectTimer = setTimeout(function () {
      reconnectTimer = null;
      connect();
    }, wait);
  }

  async function connect() {
    if (socket && (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)) {
      return;
    }
    clearTimers();
    var settings = await getSettings();
    var providers = await loadProviders();
    var active = activeProviderEntries(providers);
    var token = String(settings.authToken || "").trim();
    var server = String(settings.llmRouterServerUrl || settings.serverUrl || "").trim();
    var expiresAt = Number(settings.authTokenExpiresAt || 0);
    var refreshToken = String(settings.refreshToken || "").trim();
    if (server && token && refreshToken && expiresAt > 0 && expiresAt <= Date.now() + 60000) {
      try {
        token = String((await refreshAuthToken(server, refreshToken)) || token);
      } catch (error) {
        updateStatus({ connected: false, linked: false, lastError: error && error.message ? error.message : "Pairing expired. Pair the extension again." });
        return;
      }
    }
    updateStatus({
      enabled: settings.llmRouterEnabled !== false,
      hasProviders: active.length > 0,
      activeProviders: active.map(function (entry) { return entry.def.id; }),
      serverUrl: server
    });
    if (settings.llmRouterEnabled === false) {
      updateStatus({ connected: false, linked: false, lastError: "Free AI router is disabled in Options." });
      return;
    }
    if (!active.length) {
      updateStatus({ connected: false, linked: false, lastError: "Enable and configure at least one free AI provider in Options." });
      return;
    }
    if (!token) {
      updateStatus({ connected: false, linked: false, lastError: "Sign in to General Bots before connecting the router." });
      return;
    }
    if (!server) {
      updateStatus({ connected: false, linked: false, lastError: "Set the General Bots server URL first." });
      return;
    }
    var url = toWebSocketBase(server) + "/ws/free-router?access_token=" + encodeURIComponent(token);
    var ws;
    try {
      ws = new WebSocket(url);
    } catch (error) {
      updateStatus({ connected: false, lastError: "Invalid free AI router URL." });
      scheduleReconnect();
      return;
    }
    socket = ws;
    ws.onopen = function () {
      if (socket !== ws) return;
      reconnectDelay = 1000;
      updateStatus({ connected: true, lastError: "" });
      sendFrame({
        type: "hello",
        version: 2,
        plan: "free",
        providers: active.map(function (entry) { return entry.def.id; }),
        models: announcedModels(providers)
      });
      clearTimers();
      heartbeatTimer = setInterval(function () {
        sendFrame({ type: "ping" });
      }, KEEPALIVE_MS);
    };
    ws.onmessage = function (event) {
      var frame;
      try { frame = JSON.parse(event.data); } catch (error) { return; }
      if (frame.type === "request") {
        enqueue(frame);
      } else if (frame.type === "linked") {
        updateStatus({ linked: true, lastError: "" });
      } else if (frame.type === "unlink") {
        clearProviders().then(function () {
          updateStatus({ hasProviders: false, activeProviders: [], linked: false, connected: false });
          try { ws.close(); } catch (error) { /* already closed */ }
        });
      } else if (frame.type === "error" && frame.error === "device-revoked") {
        updateStatus({ connected: false, linked: false, lastError: frame.message || "This device was revoked. Pair the extension again." });
        try { ws.close(); } catch (error) { /* already closed */ }
      } else if (frame.type === "ready") {
        updateStatus({ connected: true });
      }
    };
    ws.onerror = function () {
      if (socket === ws) updateStatus({ connected: false, lastError: "Free AI router connection failed." });
    };
    ws.onclose = function () {
      if (socket !== ws) return;
      socket = null;
      clearTimers();
      updateStatus({ connected: false, linked: false });
      reconnectDelay = Math.min(reconnectDelay * 2, 30000);
      scheduleReconnect(reconnectDelay);
    };
  }

  function reconnectNow() {
    if (socket) {
      try { socket.close(); } catch (error) { /* ignore */ }
      socket = null;
    }
    clearTimers();
    if (reconnectTimer) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    reconnectDelay = 1000;
    connect();
  }

  function init() {
    if (initialized) return;
    initialized = true;
    chrome.storage.onChanged.addListener(function (changes, area) {
      if (area !== "sync") return;
      if (changes.llmRouterEnabled || changes.llmRouterServerUrl ||
          changes.serverUrl || changes.authToken ||
          changes.refreshToken || changes.authTokenExpiresAt) {
        if (!refreshing) reconnectNow();
      }
    });
    chrome.runtime.onMessage.addListener(function (message, sender, sendResponse) {
      var action = message && message.action;
      if (!action || String(action).indexOf("llmRouter") !== 0) return false;
      if (action === "llmRouterStatus") {
        sendResponse(Object.assign({}, status));
        return false;
      }
      if (action === "llmRouterReconnect") {
        reconnectNow();
        sendResponse({ success: true });
        return false;
      }
      if (action === "llmRouterPair") {
        Promise.resolve()
          .then(function () { return pairWithServer(message.code, message.serverUrl); })
          .then(function (data) {
            return { success: true, email: data.email || "", user_id: data.user_id || "" };
          })
          .catch(function (error) {
            return { success: false, error: error && error.message ? error.message : String(error) };
          })
          .then(sendResponse);
        return true;
      }
      if (action === "llmRouterClear") {
        clearProviders().then(function () {
          updateStatus({ hasProviders: false, activeProviders: [], connected: false, linked: false, lastError: "" });
          reconnectNow();
          sendResponse({ success: true });
        });
        return true;
      }
      if (action === "llmRouterSaveProviders") {
        Promise.resolve()
          .then(function () {
            var incoming = message.providers && typeof message.providers === "object" ? message.providers : {};
            var normalized = {};
            providersList().forEach(function (def) {
              if (!incoming[def.id]) return;
              var cfg = normalizeProviderConfig(def, incoming[def.id], false);
              if (def.kind === "kiro" && cfg.credentials) {
                cfg.credentials = JSON.stringify(normalizeKiroCredentials(cfg.credentials));
              }
              normalized[def.id] = cfg;
            });
            return saveProviders(normalized);
          })
          .then(function () {
            updateStatus({ hasProviders: true, lastError: "" });
            reconnectNow();
            return { success: true };
          })
          .catch(function (error) {
            return { success: false, error: error && error.message ? error.message : String(error) };
          })
          .then(sendResponse);
        return true;
      }
      return false;
    });
    connect();
  }

  globalThis.LLMRouter = {
    init: init,
    status: function () { return Object.assign({}, status); },
    reconnect: reconnectNow,
    normalizeKiroCredentials: normalizeKiroCredentials,
    announcedModels: announcedModels
  };
})();
