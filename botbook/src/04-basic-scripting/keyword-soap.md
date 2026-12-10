# SOAP 🟡 BETA

`SOAP` calls a SOAP operation described by a WSDL URL.

## Syntax

```basic
response = SOAP "https://example.com/service?wsdl", "GetPrice", #{ sku: "ABC" }
```

The three arguments are the WSDL location, the operation name and a parameter
map. The call has a 120-second timeout and returns the parsed response as a
dynamic value.

## Example

```basic
result = SOAP wsdl_url, "LookupCustomer", #{ id: customer_id }
TALK "Customer: " + result.name
```

## Limits

- The operation must exist in the WSDL; the keyword does not discover or
  validate it for you.
- The parameter map is converted to JSON and then to the SOAP envelope by the
  implementation. Nested arrays and complex types may not round-trip the way a
  hand-written envelope would.
- A SOAP fault is returned as an error.
- There is no WS-Security or certificate argument; use the shared HTTP client's
  configuration and headers where applicable.

Implementation: `botserver/crates/botbasic_ai/src/keywords/http_operations/register_set_header_keyword.rs`
(`register_soap_keyword`) and its `execute_soap` helper.

See also [POST](./keyword-post.md), [SET HEADER](./keyword-set-header.md) and
[the generated HTTP reference](./generated/http.md).
