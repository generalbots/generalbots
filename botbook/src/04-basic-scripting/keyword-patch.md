# PATCH 🟡 BETA

`PATCH "url", data` sends a JSON PATCH request and returns a response map.

## Syntax

```basic
response = PATCH "https://api.example.com/items/42", #{ name: "new name" }
```

The body is serialized as JSON and sent with `application/json` unless a
`Content-Type` header was staged. The call has a 60-second timeout.

The result has `status`, `statusText`, `headers`, `data` and `truncated`, the
same shape as `POST`, `PUT` and `DELETE HTTP`.

## Example

```basic
SET HEADER "Authorization", "Bearer " + token
response = PATCH "https://api.example.com/contacts/" + id, #{ phone: phone }
TALK "Status: " + response.status
```

## Limits

- `PATCH` takes URL and data; there is no `WITH` keyword form.
- A non-2xx response is returned, not raised.
- The shared HTTP client applies redirect and SSRF checks; a refused URL raises
  an error.
- Headers staged with `SET HEADER` apply to this call and remain until cleared.

Implementation: `botserver/crates/botbasic_ai/src/keywords/http_operations/register_http_operations.rs`.

See also [POST](./keyword-post.md), [PUT](./keyword-put.md) and
[the generated HTTP reference](./generated/http.md).
