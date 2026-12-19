# Products API 🟡 BETA

> **The HTTP contract behind the Products app.** The route list is generated from
> the router — [API / products](./generated/api-products.md) — and this page
> documents the bodies, answers and record model.

The code is `botserver/crates/botproducts/`. Two routers are mounted:

| Router | File | Serves |
|---|---|---|
| `configure_products_api_routes()` | `botserver/crates/botproducts/src/list_price_lists.rs:224-237` | the JSON `/api/products/*` routes |
| `configure_products_routes()` | `botserver/crates/botproducts/src/handle_product_detail_view.rs:240-274` | the `/api/ui/products/*` HTML fragments |

Both are merged by `add_products_routes()`
(`botserver/src/main_module/server/server_layers.rs:259-274`), called from
`botserver/src/main_module/server/run_axum_server.rs:344-345` under the
`products` feature (`botserver/Cargo.toml:164`, part of `all-apps`).

> **The generated page over-reports twice.** `scripts/gen_api_reference.py` reads
> every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`) and does not evaluate `#[cfg]` or
> whether a router is merged. [`generated/api-products.md`](./generated/api-products.md)
> therefore lists `PUT`/`DELETE` on `/api/products/items`, verbs on
> `/:id/stock` and `/:id/movements` that are not registered, and three
> `/api/products/inventory/*` routes that are never mounted. The tables below are
> authoritative.

### Declared but not mounted

`configure_products_inventory_routes()` (`botserver/crates/botproducts/src/routes.rs:14-24`)
registers five paths that no code merges: `/api/products/inventory/quote/:id`,
`/api/products/inventory/build`, `/api/products/inventory/adjust`,
`/api/pos/sales` and `/api/pos/sales/validate-stock`. Their handlers are
in-memory demonstrations — `price_quote` prices a hard-coded sample product and
`adjust_inventory` echoes the requested delta without touching the database
(`botproducts/src/routes.rs:82-166`). The pricing engine, POS, warehouse stock levels and
product variants behind `pricing.rs`, `pos.rs` and `inventory.rs` are therefore
unreachable over HTTP.

`/api/products/pricelists` (no hyphen) is a **different** path from the JSON
`/api/products/price-lists`: it is a GET-only HTML fragment registered by
`configure_misc_routes()` (`botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs:366`).

## Table of Contents

  - [Declared but not mounted](#declared-but-not-mounted)
- [Authentication, roles and tenant scope](#authentication-roles-and-tenant-scope)
- [Response conventions](#response-conventions)
- [Record models](#record-models)
- [Items](#items)
- [Services](#services)
  - [Service tax](#service-tax)
- [Categories and price lists](#categories-and-price-lists)
- [Statistics and low stock](#statistics-and-low-stock)
- [Dashboard fragments](#dashboard-fragments)
- [What the app calls, and what breaks](#what-the-app-calls-and-what-breaks)
- [Not present](#not-present)
- [See also](#see-also)

## Authentication, roles and tenant scope

`/api/products/**` is authenticated in full; no entry for it exists in the
anonymous allowlist, and the public storefront reads `/api/catalog/products`
instead (`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs:86-89`).
RBAC admits `GET` to any authenticated caller and requires `Admin` or
`SuperAdmin` for `POST`, `PUT` and `DELETE`
(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/rest_routes.rs:130-136`).
The `/api/ui/products/**` fragments need only authentication
(`rbac_middleware/routes_user/ui.rs:58`).

Scope is resolved from verified credentials only:

- Writes call `verified_branch()` — the signed `branch_id` claim first, then the
  session cache — and answer `401` when no branch resolves. There is no
  default-branch fallback for a write
  (`botserver/crates/botproducts/src/write_scope.rs:24-36`,
  `create_product.rs:9-13`).
- Reads fall back to the default bot's branch
  (`list_price_lists.rs:13-14`, `adjust_stock.rs:130-131`). The process default
  is the nil branch when the server has not resolved a bot
  (`server_layers.rs:262-268`).
- Product and stock updates filter on `id` **and** `branch_id`, so a foreign UUID
  answers `404` (`create_product.rs:201-252`, `adjust_stock.rs:22-26`).

Two handlers break that rule: `GET/PUT/DELETE /api/products/services/:id` and
`GET /api/products/items/:id/movements` filter on the path UUID only
(`adjust_stock.rs:177-254`, `list_price_lists.rs:88-95`).

## Response conventions

| Situation | Answer |
|---|---|
| Read or create a record | The resource JSON itself, no envelope |
| List | A bare array |
| Pagination | `limit` (default 50) and `offset` on items and services; none elsewhere |
| Successful delete | `204 No Content` (`create_product.rs:256-281`, `adjust_stock.rs:238-254`) |
| Missing record in this branch | `404` with the localized envelope |
| Database failure | `500` with `code: "error-db-unavailable"` |

Errors are `{code, message, error}` with the cause logged and never echoed
(`botserver/crates/botproducts/src/errors.rs:13-33`). Codes used here:
`error-product-not-found`, `error-service-not-found`,
`error-service-invalid-value`, `error-service-price-required`,
`error-auth-token-missing`, `error-db-unavailable`. BigDecimal columns serialize
as **strings** (`bigdecimal` `impl Serialize`), so `"price": "29.00"`, not `29.0`.

## Record models

`Product` is the `products` row
(`botserver/crates/botproducts/src/lib.rs:46-72`, canonical table
`botschema/src/billing.rs`):

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | |
| `org_id`, `bot_id` | UUID or null | **Always null on create** (`create_product.rs:24-25`) |
| `sku` | string or null | Not unique-enforced by the handler |
| `name` | string | Required on create |
| `description` | string or null | |
| `category` | string or null | Free text with two conventions: the cloud seed stores a category **id** (`seed.rs:107`), the create form and the filter dropdown send slugs (`partials/product-form.html:60-69`, `products.html:108-115`). The grid resolves an id to a name and prints anything else verbatim (`handle_products_items.rs:26-36,80-82`) |
| `category_id` | UUID or null | Never written; always null |
| `product_type` | string | Default `physical`; seeds use `plan`, `infrastructure`, `communication`, `llm-tokens` (`seed.rs:108,162,208,250`) |
| `price`, `cost` | decimal string, decimal string or null | |
| `currency` | string | Default `USD` |
| `tax_rate` | decimal string | Default `0.0` |
| `unit` | string | Default `unit` |
| `stock_quantity` | integer | Default `0`; `-1` is rendered as "Unlimited" but is a real value in arithmetic |
| `low_stock_threshold` | integer | Default `10` |
| `is_active` | boolean | Always `true` on create; a create form's `status` field is ignored |
| `is_public` | boolean | Always `false` on create |
| `images` | array | From the `images` create field; a file input cannot populate it |
| `attributes` | object | Always `{}` on create |
| `branch_id` | UUID | From the verified caller |
| `created_at`, `updated_at` | timestamp | |

One row, as `GET /api/products/items/:id` returns it inside `product`:

```json
{
  "id": "4f3c2b1a-0e9d-4c8b-9a7f-6e5d4c3b2a10",
  "org_id": null,
  "bot_id": null,
  "sku": "consulting-hour",
  "name": "Consulting — Hour",
  "description": "Technical consulting billed per hour",
  "category": "9b8a7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d",
  "product_type": "service",
  "price": "150.00",
  "cost": "80.00",
  "currency": "USD",
  "tax_rate": "0.0",
  "unit": "hour",
  "stock_quantity": 0,
  "low_stock_threshold": 10,
  "is_active": true,
  "images": [],
  "attributes": {},
  "created_at": "2026-10-01T12:00:00Z",
  "updated_at": "2026-10-02T08:15:00Z",
  "branch_id": "c1d2e3f4-a5b6-4c7d-8e9f-0a1b2c3d4e5f",
  "category_id": null,
  "is_public": false
}
```

The other models, all field-for-field the Diesel row
(`botproducts/src/lib.rs`):

| Model | Lines | Fields beyond `id`/timestamps |
|---|---|---|
| `Service` | 78-98 | `org_id`, `bot_id`, `branch_id`, `name`, `description`, `category`, `service_type`, `hourly_rate`, `fixed_price`, `currency`, `duration_minutes`, `is_active`, `attributes`, `tax_rate` |
| `ProductCategory` | 103-119 | `org_id`, `bot_id`, `branch_id`, `name`, `description`, `parent_id`, `image_url`, `sort_order`, `is_active`, `display_order` |
| `PriceList` | 121-140 | `org_id`, `bot_id`, `name`, `description`, `currency`, `is_default`, `valid_from`, `valid_until`, `customer_group`, `discount_percent`, `is_active`, `branch_id` |
| `InventoryMovement` | 154-169 | `org_id`, `bot_id`, `product_id`, `movement_type`, `quantity`, `reference_type`, `reference_id`, `notes`, `created_by`, `branch_id` |
| `ProductVariant` | 171-192 | `product_id`, `sku`, `name`, `price_adjustment`, `stock_quantity`, `attributes`, `is_active`, `global_trade_number`, `net_weight`, `gross_weight`, `width`, `height`, `length`, `color`, `size`, `images` |

`ProductVariant` is only ever read, through `GET /api/products/items/:id`; no
route creates or edits a variant.

## Items

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/products/items` | `search`, `category`, `is_active`, `low_stock`, `limit` (50), `offset` (0) | `Product[]`, ordered by name |
| POST | `/api/products/items` | create body below | `Product` |
| GET | `/api/products/items/:id` | path UUID | `{product, variants[]}` |
| PUT | `/api/products/items/:id` | update body below | `Product`, or `404` |
| DELETE | `/api/products/items/:id` | path UUID | `204`, or `404` |
| PUT | `/api/products/items/:id/stock` | `{quantity, movement_type, notes?, reference_type?, reference_id?}` | `Product` |
| GET | `/api/products/items/:id/movements` | path UUID | `InventoryMovement[]`, at most 100, newest first |

`CreateProductRequest` (`lib.rs:194-209`): `name` (required), `price` (required,
`f64`), `description`, `sku`, `category`, `product_type`, `cost`, `currency`,
`tax_rate`, `unit`, `stock_quantity`, `low_stock_threshold`, `images[]`.
`UpdateProductRequest` (`lib.rs:211-224`) adds `is_active`.

The list handler still carries an anonymous branch that filters to public,
active rows and projects display fields only, without `cost` or stock
(`create_product.rs:72-96`, `138-152`). The auth middleware refuses an
unauthenticated request before that branch runs, so in a secured deployment it
is unreachable; the storefront uses `/api/catalog/products`.

`PUT` writes only `name`, `description`, `price`, `stock_quantity`, `is_active`
and `category` (`create_product.rs:201-246`). `sku`, `cost`, `tax_rate`, `unit`
and `low_stock_threshold` are accepted by the struct and silently discarded — a
client that changes a threshold gets `200` and no change.

The grid's `category` filter compares the column verbatim
(`handle_products_items.rs:42-44`), so the slug values the dropdown offers never
match a seeded row, whose `category` is an id.

`DELETE` removes the row; there is no soft delete, so `is_active` is only
toggled by `PUT`.

`PUT /:id/stock` reads `quantity` as an absolute amount and maps
`movement_type` to the sign (`adjust_stock.rs:29-34`):

| `movement_type` | New stock |
|---|---|
| `in`, `purchase`, `return`, `adjustment_add` | current + `quantity` |
| `out`, `sale`, `adjustment_remove`, `damage` | current − `quantity` |
| `set` | `quantity` |
| anything else | current + `quantity` |

It always inserts an `inventory_movements` row with the same type and quantity
(`adjust_stock.rs:44-62`); that table is the only movement history, and its list
route ignores the branch. No stock check prevents a negative result.

## Services

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/products/services` | `search`, `category`, `is_active`, `limit`, `offset` | `Service[]`, ordered by name |
| POST | `/api/products/services` | create body | `Service` |
| GET | `/api/products/services/:id` | path UUID | `Service` |
| PUT | `/api/products/services/:id` | update body | `Service` |
| DELETE | `/api/products/services/:id` | path UUID | `204` |
| POST | `/api/products/services/:id/tax` | `{value?}` plus `?name=` | the tax breakdown |

Create takes `name` (required), `description`, `category`, `service_type`
(`hourly`, `fixed` or `recurring`; `billing_type` is accepted as an alias),
exactly one applicable rate (`hourly_rate` for hourly, `fixed_price` for fixed
and recurring, or the legacy `price`), `currency`, `duration_minutes`, `unit`,
`billing_cycle`, `trial_days`, `min_hours`, `max_hours`, `taxable`, `status`
and `is_active`. Blank/omitted rates, negative or non-numeric rates and
conflicting rate fields answer `400` before insert; a deliberate `0` is stored.
`currency` defaults to `"USD"`, `is_active` defaults to `true`, `tax_rate` to
`0.0`; `unit`, recurring, hours and taxable controls are stored in
`attributes`. Update accepts the same fields as partial updates, keeps omitted
values and validates the rate against the resulting type. The by-id routes
require the caller's verified branch.

### Service tax

`POST /api/products/services/:id/tax` (`service_tax.rs:51-76`) resolves the
service by UUID, or by `ILIKE %name%` when the path segment is not a UUID (the
`name` query parameter is used only when the id **is** a UUID). It takes an
optional `value` override, otherwise the service's `fixed_price` and then
`hourly_rate`; no price at all is `400 error-service-price-required`.

Rates load from `billing_tax_rates` for the branch (falling back to the engine
defaults, reported as `rate_source: "default"`), and a non-zero per-service
`tax_rate` is split proportionally across IRPJ, CSLL, PIS-COFINS and ISS. The
answer is `{service: {id, name, service_type}, service_value, breakdown, rates,
rate_source}` (`service_tax.rs:175-190`). A calculation is also inserted into the
tax audit table, and a failed insert only logs (`service_tax.rs:164-173`).

The branch is the default bot's, not the caller's (`service_tax.rs:63`), so a
multi-tenant deployment computes another tenant's service with the default
branch's rates.

## Categories and price lists

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/products/categories` | — | `ProductCategory[]`, active only, by `sort_order` |
| POST | `/api/products/categories` | `{name, description?, parent_id?, image_url?}` | `ProductCategory` |
| GET | `/api/products/price-lists` | — | `PriceList[]`, active only, by name |
| POST | `/api/products/price-lists` | `{name, description?, currency?, discount_percent?, customer_group?, valid_from?, valid_until?}` | `PriceList` |

Create-category computes `sort_order` as the branch maximum plus one
(`adjust_stock.rs:294-312`), sets `is_active: true`, and leaves `org_id`,
`bot_id` and `display_order` null. There is no category update or delete route.

Create-price-list stores `is_default: false` unconditionally, defaults the
currency to `USD` and validates it as a 3-letter code, treats empty dates as
optional, parses `valid_from`/`valid_until` as `YYYY-MM-DD` and answers
`400 error-invalid-value` for malformed or reversed ranges, and validates
`discount_percent` as a finite `0..=100` percentage off the base price.
Unknown fields are rejected, so a markup or unsupported list type is never
stored as a discount. There is no way to promote a list to default and
no update or delete route.

## Statistics and low stock

`GET /api/products/stats` answers `ProductStats`
(`botserver/crates/botproducts/src/lib.rs:299-309`,
`list_price_lists.rs:97-192`):

| Field | Meaning |
|---|---|
| `total_products`, `active_products` | Branch row counts |
| `total_services`, `active_services` | Branch row counts |
| `low_stock_count` | Active products with `stock_quantity <= low_stock_threshold` |
| `categories_count`, `price_lists_count` | Active rows in the branch |
| `total_stock_value` | Σ `price × stock_quantity` over active products |

`total_stock_value` multiplies by `stock_quantity` as stored, so seeded rows with
`-1` ("unlimited", `seed.rs:114`) subtract from the total.

`GET /api/products/low-stock` answers `Product[]`, active rows ordered by
ascending stock (`list_price_lists.rs:193-216`). It does not compute a deficit and
does not join the category name — the client resolves `category` itself.

## Dashboard fragments

`configure_products_routes()` serves HTML for the Products app's HTMX regions
(`handle_product_detail_view.rs:240-274`):

| Path | Renders |
|---|---|
| `/api/ui/products/items` | the product card grid, at most 50, filters `category`, `status`, `limit` |
| `/api/ui/products/items/:id/detail` | the product detail panel |
| `/api/ui/products/items/:id/edit` | the edit form |
| `/api/ui/products/items/:id/debug` | a fixed `products debug ok` string |
| `/api/ui/products/services` | the service table |
| `/api/ui/products/pricelists` | the price-list table, filters `currency` before `limit` |
| `/api/ui/products/stats/total-products`, `/total-services`, `/pricelists`, `/active` | one counter each, as text |
| `/api/ui/products/search` | up to 20 matching rows for `?q=` |

## What the app calls, and what breaks

The Products app (`botui/ui/suite/products/products.html`) uses HTMX: the grid,
tables and counters are fragments above, and the three modals post JSON through
`hx-ext="json-enc"`.

| Call | Works |
|---|---|
| `POST /api/products/items` (`partials/product-form.html:2`) | yes, but the form's `status`, `taxable` and `image` fields are not in the request struct and are dropped, and a file input cannot be sent as JSON |
| `POST /api/products/services` (`partials/service-form.html:2`) | yes — maps the selected type to exactly one numeric rate; invalid or conflicting values keep the form open with the error |
| `POST /api/products/price-lists` (`partials/pricelist-form.html:2`) | yes — the form posts typed fields to the hyphenated JSON route and refreshes the currency-filtered table, summary count and Compare cache; the GET-only HTML refresh route remains `/api/products/pricelists` |
| `GET /api/products/pricelists/{id}` ("View" button, `handle_products_pricelists.rs:101`) | **no** — not mounted |
| `GET /api/products/services/{id}` ("View" button, `handle_products_items.rs:238`) | mounted, but it answers JSON into an HTML region |

The product detail panel's save posts `PUT /api/products/items/{id}`
(`handle_product_detail_view.rs:141`), which is mounted.

## Not present

| Claim | Reality |
|---|---|
| `GET /api/products/items` returning `{items, pagination}` | A bare `Product[]`; `limit`/`offset` only, no total |
| Query `categoryId`, `lowStock`, `page` | The fields are `category`, `low_stock`, `offset` |
| Creating an item with `status`, `minimumStock`, `unitPrice`, `currency` camelCase | `is_active` is not a create field, `low_stock_threshold` and `price` are snake_case, and the currency is optional |
| `DELETE /api/products/items/:id` answering `{deleted: true}` or soft-deleting | `204 No Content`, hard delete |
| `PUT /:id/stock` answering `previousStock`/`newStock`/`adjustment` | Returns the updated `Product`; the movement is the audit trail |
| `GET /:id/movements?limit=&offset=` with a `{itemId, movements, total}` envelope | A bare array, fixed at 100 rows, no parameters |
| `unitPrice` on services | Services carry `hourly_rate` or `fixed_price`, never `unitPrice` |
| Service `unit` and editable `fixedPrice` | No `unit` column; `unit` lives in `attributes.unit` and `fixed_price` is accepted on update |
| `GET /api/products/categories` with `itemCount`; nested categories | No count is computed; `parent_id` exists but no tree is assembled |
| `GET /api/products/price-lists` with `itemCount` and a default switch | No item count; `is_default` is always false on create |
| `GET /api/products/stats` with `currency`, `outOfStockItems`, `lastUpdated` | Eight counters only, no currency, no timestamp, no out-of-stock split |
| `GET /api/products/low-stock` with `deficit`, `categoryName` | The bare product rows |
| `/api/products/inventory/*`, `/api/pos/sales*` | Router never merged; handlers are in-memory demos |
| Product variants, price-list items, promotions, warehouses | A type or table exists, but no mounted route writes or serves them; `barcode` appears only in the in-memory POS model (`inventory.rs:25`) |

## See also

- [API / products](./generated/api-products.md) — generated route inventory
- [Billing API](./billing-api.md) — invoices, payments and subscriptions
- [Files API](./files-api.md) — storing product images
- [Tasks API](./tasks-api.md) — task management tied to product operations
