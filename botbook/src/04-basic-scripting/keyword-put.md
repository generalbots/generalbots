# PUT 🟡 BETA

`PUT "url", data` sends a JSON PUT request and returns a response map.

## Syntax

```basic
response = PUT "https://api.example.com/items/42", #{ name: "replacement" }
```

The body is serialized as JSON and sent with `application/json` unless a
`Content-Type` header was staged. The call has a 60-second timeout.

The result has `status`, `statusText`, `headers`, `data` and `truncated`, the
same shape as `POST`, `PATCH` and `DELETE HTTP`.

## Example

```basic
SET HEADER "Authorization", "Bearer " + token
response = PUT "https://api.example.com/settings", settings_map
TALK "Saved: " + response.status
```

## Limits

- `PUT` takes URL and data; there is no `WITH` keyword form.
- A non-2xx response is returned, not raised.
- The shared HTTP client applies redirect and SSRF checks; a refused URL raises
  an error.
- Headers staged with `SET HEADER` apply to this call and remain until cleared.

Implementation: `botserver/crates/botbasic_ai/src/keywords/http_operations/register_http_operations.rs`.

See also [POST](./keyword-post.md), [PATCH](./keyword-patch.md) and
[the generated HTTP reference](./generated/http.md).
