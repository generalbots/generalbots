# SET HEADER 🟡 BETA

`SET HEADER "name", "value"` stages an HTTP header for the next request made by
the HTTP keywords in the same script thread.

## Syntax

```basic
SET HEADER "Authorization", "Bearer " + token
SET HEADER "X-Tenant", tenant
```

`SET_HEADER(...)` is the function-compatible spelling. `CLEAR HEADERS` and
`CLEAR_HEADERS` remove all staged headers.

## Example

```basic
SET HEADER "Accept", "application/json"
response = POST "https://api.example.com/items", #{ name: "widget" }
```

## Limits

- Headers are thread-local. They apply to the HTTP helper that reads them in the
  same script execution; they are not a global client configuration.
- `SET HEADER` takes exactly name and value. There is no map form.
- Header values are not validated; do not put secrets in logs or error text.
- `CLEAR HEADERS` is a separate statement, not an argument to `SET HEADER`.

Implementation: `botserver/crates/botbasic_ai/src/keywords/http_operations/register_set_header_keyword.rs`.

See also [POST](./keyword-post.md), [PUT](./keyword-put.md) and
[the generated HTTP reference](./generated/http.md).
