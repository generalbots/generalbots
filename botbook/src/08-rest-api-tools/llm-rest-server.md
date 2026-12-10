# LLM Tools, Not a Separate REST Server 🟡 BETA

General Bots does not run an "LLM REST server" and has no
`/llm-server/dialogs/start`, `/llm-server/dk/talk` or per-dialog REST endpoint
on port 1111. A `.bas` file with `PARAM`/`DESCRIPTION` headers becomes a tool
definition in the `basic_tools` table; the model calls it during a chat turn,
and the pipeline executes it. The only HTTP transports are the normal REST and
WebSocket surfaces described in this chapter.

## What the header compiles to

```basic
PARAM city AS string LIKE "Seattle" DESCRIPTION "City for the weather lookup"
DESCRIPTION "Get the current weather for a city"

data = GET "https://api.example.com/weather?q=" + city
RETURN data
```

- Tool name = the file name without `.bas`.
- `PARAM` lines become the typed properties; `DESCRIPTION` becomes the tool
  description the model sees.
- The definition is stored in `basic_tools` and advertised to the model in both
  MCP (`input_schema`) and OpenAI function format.
- All declared parameters are required; nested and array parameters are not
  supported.

## MCP and OpenAI shapes

The compiler emits the same definition in both formats:

```json
{
  "name": "weather",
  "description": "Get the current weather for a city",
  "input_schema": {
    "type": "object",
    "properties": {
      "city": { "type": "string", "description": "City for the weather lookup" }
    },
    "required": ["city"]
  }
}
```

```json
{
  "type": "function",
  "function": {
    "name": "weather",
    "description": "Get the current weather for a city",
    "parameters": {
      "type": "object",
      "properties": {
        "city": { "type": "string", "description": "City for the weather lookup" }
      },
      "required": ["city"]
    }
  }
}
```

## Parameter types

| Declared type | JSON schema type |
|---|---|
| `string`, `text` | `string` |
| `integer`, `int`, `number` | `integer` |
| `float`, `double`, `decimal` | `number` |
| `boolean`, `bool` | `boolean` |
| `date` | `string` (date format) |

Examples come from the `LIKE` clause. Validation and storage stay in the script
body — the schema is a description for the model, not a validator.

## Calling an external API

Use the BASIC HTTP keywords (`GET`, `POST`, `PUT`, `PATCH`, `DELETE HTTP`,
`SET HEADER`) and take credentials from the resolved integration/Vault value,
never from `BOT MEMORY` or the script text. The response is data; let the model
turn it into prose.

## Where to read more

- [Parameter declaration](param-declaration.md) — the `PARAM` grammar
- [Tool definition](tool-definition.md) — the compiled contract
- [MCP format](mcp-format.md) and [OpenAI format](openai-format.md) — wire shapes
- The Dev edition's "Tools, MCP, and model providers" page — the runtime path
  (this page corrects the old "LLM REST server" claim)
