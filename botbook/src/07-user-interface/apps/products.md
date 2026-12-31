# Products

Products provides a branch-scoped catalog for products and services, category
and price-list management, search/filtering and stock-aware updates through the
Suite Products app.

Only administrators can add products, services, price lists and categories. Other members can browse and search the catalog.

The sample-data boot path uses the app-owned deterministic catalog fixture. It
creates two categories, four products (including active, inactive, low-stock,
out-of-stock and unlimited-stock states), three services, two price lists and
four price-list items using branch-derived stable IDs. The live Products schema
uses `price_lists` and `price_list_items` for prices; the older
`product_price_lists`/`product_prices` tables are not used by this app router.
Re-running the sample seed is idempotent and never writes outside the sample
branch or calls an external provider.

Primary routes include `/api/products/items`, `/api/products/services`,
`/api/products/categories`, `/api/products/price-lists`,
`/api/products/price-lists/:price_list_id/items`, `/api/products/items/:id/stock`,
`/api/products/low-stock` and `/api/products/stats`. Empty, unavailable and
permission-denied states remain distinct from a genuinely empty catalog.
