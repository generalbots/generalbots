(function () {
  "use strict";

  function model(id, label) {
    return { id: id, label: label || id };
  }

  globalThis.FreeProviders = {
    list: [
      {
        id: "kiro",
        label: "Kiro",
        kind: "kiro",
        description: "Kiro Free (OAuth/social login or Builder ID token JSON from Kiro CLI).",
        keyLabel: "Kiro credentials (JSON or refresh token)",
        keyPlaceholder: '{"access_token":"...","refresh_token":"...","profile_arn":"..."}',
        baseUrl: "",
        requiresKey: true,
        defaultModels: [
          model("auto", "Auto (Kiro router)"),
          model("claude-sonnet-4-5", "Claude Sonnet 4.5"),
          model("deepseek-3.2", "DeepSeek 3.2"),
          model("minimax-m2.5", "MiniMax M2.5"),
          model("glm-5", "GLM-5"),
          model("qwen3-coder-next", "Qwen3 Coder Next")
        ]
      },
      {
        id: "kilo",
        label: "Kilo Free",
        kind: "openai",
        description: "Kilo gateway keyless :free models (verified 2026-12-21; availability can vary).",
        keyLabel: "Kilo API token (optional; leave blank for keyless)",
        keyPlaceholder: "leave blank for keyless",
        baseUrl: "https://api.kilo.ai/api/gateway",
        requiresKey: false,
        keylessAuth: "",
        defaultSelected: true,
        defaultModels: [
          model("openrouter/free", "OpenRouter Free"),
          model("nvidia/nemotron-3.5-lightning:free", "Nemotron 3.5 Lightning")
        ]
      },
      {
        id: "nvidia",
        label: "NVIDIA NIM",
        kind: "openai",
        description: "NVIDIA build.nvidia.com free trial endpoints (OpenAI-compatible).",
        keyLabel: "NVIDIA API key (nvapi-...)",
        keyPlaceholder: "nvapi-...",
        baseUrl: "https://integrate.api.nvidia.com/v1",
        requiresKey: true,
        defaultModels: [
          model("minimaxai/minimax-m3.1-flash", "MiniMax M3.1 Flash"),
          model("z-ai/glm-5.3-flash", "GLM 5.3 Flash"),
          model("nvidia/nemotron-3.5-super-vl-120b-a12b", "Nemotron 3.5 Super VL"),
          model("nvidia/nemotron-3-ultra-550b-a55b", "Nemotron 3 Ultra"),
          model("nvidia/nemotron-3.5-lightning-30b-a3b", "Nemotron 3.5 Lightning"),
          model("nvidia/nemotron-3.5-bolt-e4b", "Nemotron 3.5 Bolt"),
          model("poolside/laguna-xs-2.1", "Laguna XS 2.1"),
          model("stepfun-ai/step-5-preview", "Step 5 Preview")
        ]
      },
      {
        id: "llm7",
        label: "LLM7.io",
        kind: "openai",
        description: "LLM7.io OpenAI-compatible gateway; keyless models still work for some routes.",
        keyLabel: "LLM7 API token (optional; leave blank for keyless)",
        keyPlaceholder: "unused or free token from token.llm7.io",
        baseUrl: "https://api.llm7.io/v1",
        requiresKey: false,
        keylessAuth: "Bearer unused",
        defaultSelected: true,
        defaultModels: [
          model("default", "Default route"),
          model("gpt-oss:20b", "GPT-OSS 20B"),
          model("gpt-oss:120b", "GPT-OSS 120B"),
          model("codestral-latest", "Codestral latest"),
          model("mistral-Nemo-Instruct-2407", "Mistral Nemo Instruct"),
          model("minimax-m3", "MiniMax M3"),
          model("kimi-k2.7-code", "Kimi K2.7 Code"),
          model("gemma-3-27b", "Gemma 3 27B")
        ]
      },
      {
        id: "freeai",
        label: "FreeAI (freeai.com)",
        kind: "openai",
        description: "FreeAI coding agent free models (auto router, free models only).",
        keyLabel: "FreeAI API token",
        keyPlaceholder: "freeai token",
        baseUrl: "https://www.freeai.com/api/v1",
        requiresKey: true,
        defaultModels: [
          model("auto/coding:free", "Auto coding (free)"),
          model("auto:free", "Auto (free)"),
          model("auto/fast:free", "Auto fast (free)"),
          model("auto/reasoning:free", "Auto reasoning (free)")
        ]
      },
      {
        id: "free_ai",
        label: "Free.ai",
        kind: "openai",
        description: "Free.ai OpenAI-compatible endpoint (keyless verified; sk-free key optional).",
        keyLabel: "Free.ai API key (optional: sk-free-...)",
        keyPlaceholder: "sk-free-... or leave blank",
        baseUrl: "https://api.free.ai/v1",
        requiresKey: false,
        keylessAuth: "Bearer unused",
        defaultSelected: true,
        defaultModels: [
          model("auto", "Auto"),
          model("auto-coding", "Auto coding"),
          model("auto-reasoning", "Auto reasoning"),
          model("auto-fast", "Auto fast"),
          model("qwen7b", "Qwen 7B")
        ]
      },
      {
        id: "pollinations",
        label: "Pollinations",
        kind: "openai",
        description: "Pollinations OpenAI-compatible endpoint (keyless availability depends on current model alias).",
        keyLabel: "Pollinations API key (optional)",
        keyPlaceholder: "leave blank for keyless",
        baseUrl: "https://text.pollinations.ai/openai",
        requiresKey: false,
        keylessAuth: "",
        defaultModels: [
          model("openai-fast", "OpenAI Fast (GPT-OSS 20B)"),
          model("openai", "OpenAI (alias)")
        ]
      },
      {
        id: "openrouter",
        label: "OpenRouter (free models)",
        kind: "openai",
        description: "OpenRouter free models (model ids ending in :free).",
        keyLabel: "OpenRouter API key (sk-or-...)",
        keyPlaceholder: "sk-or-...",
        baseUrl: "https://openrouter.ai/api/v1",
        requiresKey: true,
        defaultModels: [
          model("deepseek/deepseek-r1:free", "DeepSeek R1 (free)"),
          model("meta-llama/llama-3.3-70b-instruct:free", "Llama 3.3 70B (free)"),
          model("qwen/qwen3-coder:free", "Qwen3 Coder (free)"),
          model("google/gemma-3-27b-it:free", "Gemma 3 27B (free)")
        ]
      },
      {
        id: "groq",
        label: "Groq (free tier)",
        kind: "openai",
        description: "Groq OpenAI-compatible API with a free developer tier.",
        keyLabel: "Groq API key (gsk_...)",
        keyPlaceholder: "gsk_...",
        baseUrl: "https://api.groq.com/openai/v1",
        requiresKey: true,
        defaultModels: [
          model("openai/gpt-oss-20b", "GPT-OSS 20B"),
          model("openai/gpt-oss-120b", "GPT-OSS 120B"),
          model("qwen/qwen3-32b", "Qwen3 32B"),
          model("llama-3.3-70b-versatile", "Llama 3.3 70B")
        ]
      },
      {
        id: "cerebras",
        label: "Cerebras (free tier)",
        kind: "openai",
        description: "Cerebras inference API with free developer limits.",
        keyLabel: "Cerebras API key (csk-...)",
        keyPlaceholder: "csk-...",
        baseUrl: "https://api.cerebras.ai/v1",
        requiresKey: true,
        defaultModels: [
          model("gpt-oss-120b", "GPT-OSS 120B"),
          model("llama-3.3-70b", "Llama 3.3 70B"),
          model("qwen-3-32b", "Qwen 3 32B")
        ]
      },
      {
        id: "gemini",
        label: "Google Gemini (free tier)",
        kind: "openai",
        description: "Gemini API through its OpenAI-compatible endpoint.",
        keyLabel: "Gemini API key (AIza...)",
        keyPlaceholder: "AIza...",
        baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
        requiresKey: true,
        defaultModels: [
          model("gemini-2.5-flash", "Gemini 2.5 Flash"),
          model("gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite"),
          model("gemini-2.5-pro", "Gemini 2.5 Pro")
        ]
      },
      {
        id: "mistral",
        label: "Mistral (free tier)",
        kind: "openai",
        description: "Mistral La Plateforme OpenAI-compatible API.",
        keyLabel: "Mistral API key",
        keyPlaceholder: "Mistral API key",
        baseUrl: "https://api.mistral.ai/v1",
        requiresKey: true,
        defaultModels: [
          model("mistral-small-latest", "Mistral Small"),
          model("open-mistral-nemo", "Mistral Nemo"),
          model("codestral-latest", "Codestral")
        ]
      },
      {
        id: "custom",
        label: "Custom OpenAI-compatible",
        kind: "openai",
        description: "Any OpenAI-compatible endpoint (set the base URL and model ids).",
        keyLabel: "API key (optional)",
        keyPlaceholder: "Bearer key or leave blank",
        baseUrl: "",
        requiresKey: false,
        keylessAuth: "",
        defaultModels: []
      }
    ],
    defaultSelected: function (def) {
      return !!(def && def.defaultSelected === true && def.requiresKey === false);
    },
    byId: function (id) {
      var list = globalThis.FreeProviders.list;
      for (var i = 0; i < list.length; i++) {
        if (list[i].id === id) return list[i];
      }
      return null;
    }
  };
})();
