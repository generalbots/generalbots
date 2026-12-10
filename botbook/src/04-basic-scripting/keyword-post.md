# POST 🟡 BETA

`POST "url", data` sends a JSON request and returns a response map.

## Syntax

```basic
response = POST "https://api.example.com/items", #{ name: "widget" }
```

The body is serialized as JSON. If no `Content-Type` header was staged with
`SET HEADER`, it defaults to `application/json`. The call has a 60-second
timeout.

## Result

| Key | Meaning |
|---|---|
| `status` | numeric HTTP status |
| `statusText` | canonical reason phrase |
| `headers` | response headers |
| `data` | parsed JSON body, or the body as a string |
| `truncated` | whether the body was cut at the size limit |

## Example

```basic
SET HEADER "Authorization", "Bearer " + token
response = POST "https://api.example.com/orders", #{ id: order_id }
IF response.status = 201 THEN
    TALK "Created"
ELSE
    TALK "Failed: " + response.status
END IF
```

## Limits

- `POST` takes URL and data. There is no `POST ... WITH ...` keyword form; the
  second argument is the body.
- A non-2xx response does not raise; inspect `status`.
- Redirects and SSRF checks are applied by the shared HTTP client. A refused URL
  raises an error.
- Use `SET HEADER`/`CLEAR HEADERS` for headers; they are thread-local.

Implementation: `botserver/crates/botbasic_ai/src/keywords/http_operations/register_http_operations.rs`
and `execute_http_request.rs`.

See also [PUT](./keyword-put.md), [PATCH](./keyword-patch.md) and
[the generated HTTP reference](./generated/http.md).
