# Products 🟢 GA - Product & Service Catalog

> **Manage your complete product and service offerings**


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/products-screen.svg" alt="Products Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Products is your catalog management solution following Microsoft Dynamics nomenclature. Maintain your product inventory, service offerings, and price lists for use across CRM quotes and billing invoices.

---

## Key Concepts (Dynamics Nomenclature)

| Entity | Description |
|--------|-------------|
| **Product** | Physical or digital item for sale |
| **Service** | Service offering (hourly, fixed, recurring) |
| **Price List** | Pricing tier with currency and validity dates |

### Entity Relationships

```
Product/Service ──► Price List ──► Quote/Invoice Line Items
```

---

## Features

### Product Catalog

Manage your product inventory:

- **Name** - Product name
- **Description** - Product details
- **SKU** - Stock keeping unit code
- **Category** - Product classification (managed categories plus legacy values)
- **Price** - Base price
- **Cost** - Acquisition cost (optional)
- **Unit** - Unit of measure
- **Stock** - Finite quantity, or `-1` for unlimited stock
- **Status** - Active or Inactive

Creating a product validates name, non-negative price/cost/tax, unit, stock (`-1` or
more) and low-stock threshold before inserting into the caller's branch. Update
accepts partial edits and reports the offending field in a localized error.

### Product Categories

Categories are branch-scoped catalog records with a name, description, sort order
and active status. Open the **Categories** tab to list, create, edit or delete
them; the catalog filter and product form refresh their options from the managed
list. Deleting a category clears its reference from products and services in the
same branch.

Legacy products still use the built-in category labels:

| Category | Description |
|----------|-------------|
| **Software** | Software licenses and subscriptions |
| **Hardware** | Physical equipment and devices |
| **Subscription** | Recurring subscription products |
| **Consulting** | Consulting packages |
| **Training** | Training courses and materials |
| **Support** | Support packages and plans |

### Services

Track your service offerings:

- **Name** - Service name
- **Description** - Service details
- **Type** - Billing type (hourly, fixed, recurring)
- **Price** - Service rate
- **Unit** - Billing unit (hour, project, month)
- **Status** - Active or Inactive

Each service row opens an edit form that updates the same validated fields as
creation (type, single matching rate, unit, recurring cycle/trial days or
estimated hours, and taxable flag).

### Service Types

| Type | Description |
|------|-------------|
| **Hourly** | Billed per hour worked |
| **Fixed Price** | One-time fixed amount |
| **Recurring** | Monthly/annual subscription |

### Price Lists

Manage pricing across different contexts:

- **Name** - Price list name
- **Description** - Purpose or context
- **Currency** - USD, EUR, BRL, GBP, etc.
- **Items** - Number of products/services included
- **Discount** - Percentage discount applied by the list (0–100)
- **Customer Group** - Optional segment label
- **Valid From** / **Valid To** - Optional inclusive validity dates
- **Default** - Designate one default list per branch/currency
- **Status** - Active or Inactive

The price-list table shows the real stored columns (name, description, currency,
item count, discount, validity, default, status) and provides edit and delete
actions. Setting a list as default clears the previous default for the same
branch and currency; invalid date ranges or discounts outside 0–100 are rejected
before any write.

### Stock

Stock is managed in two complementary ways:

- **Product form** - Set the initial quantity (`-1` means unlimited) and low-stock
  threshold when creating or editing a product.
- **Adjust stock** - Each catalog card opens a stock modal showing current stock
  and recent movements. Movements support adding stock, removing stock or setting
  the absolute quantity; the stock change and inventory movement row commit in
  one locked transaction, and negative finite stock or invalid movement types are
  rejected with localized field errors.

---

## Summary Dashboard

Real-time catalog metrics:

| Metric | Description |
|--------|-------------|
| **Total Products** | Number of products in catalog |
| **Total Services** | Number of services offered |
| **Active Items** | Currently active products and services |
| **Price Lists** | Number of configured price lists |

---

## Navigation Tabs

| Tab | View |
|-----|------|
| **Catalog** | Product grid/list view |
| **Services** | Service table |
| **Price Lists** | Price list management |
| **Categories** | Category management |

---

## View Options

The catalog supports two view modes:

| View | Description |
|------|-------------|
| **Grid** | Visual card layout (default) |
| **List** | Compact table layout |

Toggle between views using the view buttons in the toolbar.

### Narrow windows

The catalog adapts to its own window width, not the browser width, so a
Products window split beside a second app behaves like a phone-width window.
As the catalog narrows, the mode tabs wrap and the search field and New
Product action move to separate lines instead of pushing the action past the
window edge. Services and Price Lists treat their New Service and New Price
List actions the same way.

Every mode tab and primary create action keeps a 44 px touch target in this
compact layout. The selected tab is shown by its fill, outline and shadow, so
the choice does not rely on color alone. The search results panel is clamped
to the catalog width, and the search value, results and selected tab survive a
window resize.

Cancel — the close button, the backdrop or <kbd>Escape</kbd> — closes the form
without writing anything and returns focus to the button that opened it.

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/products/items` | GET | List products with filters |
| `/api/products/items` | POST | Create new product |
| `/api/products/items/:id` | GET | Get product details |
| `/api/products/items/:id` | PUT | Update product |
| `/api/products/items/:id` | DELETE | Delete product |
| `/api/products/items/:id/stock` | PUT | Adjust stock and record a movement |
| `/api/products/items/:id/movements` | GET | List product stock movements |
| `/api/products/services` | GET | List services |
| `/api/products/services` | POST | Create new service |
| `/api/products/services/:id` | GET | Get service details |
| `/api/products/services/:id` | PUT | Update service |
| `/api/products/services/:id` | DELETE | Delete service |
| `/api/products/categories` | GET | List categories |
| `/api/products/categories` | POST | Create category |
| `/api/products/categories/:id` | PUT | Update category |
| `/api/products/categories/:id` | DELETE | Delete category |
| `/api/products/price-lists` | GET | List price lists |
| `/api/products/price-lists` | POST | Create new price list |
| `/api/products/price-lists/:id` | PUT | Update price list |
| `/api/products/price-lists/:id` | DELETE | Delete price list |
| `/api/products/price-lists/:id/items` | GET | List price list items |
| `/api/products/pricelists` | GET | Price-list HTML table (currency filter) |
| `/api/products/stats` | GET | Get catalog statistics |
| `/api/ui/products/items` | GET | Catalog cards HTML fragment |
| `/api/ui/products/items/:id/detail` | GET | Product detail modal fragment |
| `/api/ui/products/items/:id/edit` | GET | Product edit modal fragment |
| `/api/ui/products/items/:id/stock-form` | GET | Stock adjustment modal fragment |
| `/api/ui/products/services` | GET | Services table fragment |
| `/api/ui/products/services/:id/edit` | GET | Service edit modal fragment |
| `/api/ui/products/pricelists` | GET | Price lists table fragment |
| `/api/ui/products/pricelists/:id/edit` | GET | Price list edit modal fragment |
| `/api/ui/products/categories` | GET | Categories table fragment |
| `/api/ui/products/categories/:id/edit` | GET | Category edit modal fragment |
| `/api/ui/products/search` | GET | Product and service search fragment |
| `/api/ui/products/stats/*` | GET | Summary counter fragments |

Authenticated UI fragments and writes are scoped to the caller's verified tenant
branch; product detail, edit and stock fragments also filter by that branch, so a
record id from another branch resolves as not found.

---

## @ Mentions in Chat

Reference products directly in chat:

| Mention | Example |
|---------|---------|
| `@product:` | @product:Enterprise License |

Hover over a mention to see product details. Click to navigate to the record.

---

## Filtering Options

### Catalog Filters

| Filter | Options |
|--------|---------|
| **Category** | All Categories, plus the branch's managed categories |
| **Status** | Active, All, Inactive |

The search field queries both products and services by name, SKU, description or
service category. Results are grouped by type and open the matching detail/edit
modal.

### Service Filters

| Filter | Options |
|--------|---------|
| **Type** | All Types, Hourly, Fixed Price, Recurring |

### Price List Filters

| Filter | Options |
|--------|---------|
| **Currency** | All Currencies, USD, EUR, BRL, GBP |

---

## Keyboard and Focus Behavior

| Control | Action |
|---------|--------|
| `Escape` | Close the open modal, or clear the search field and results |
| `Tab` / `Shift+Tab` | Cycle focus inside an open modal |
| `Cancel` / close button / backdrop | Close the form without writing and return focus to the opener |

---

## Sample Fixture and Seeding

A deterministic catalog fixture lives at
`botserver/crates/botproducts/fixtures/seed_catalog_4769.json`. It covers two
categories, four products (active/inactive, low stock, out of stock and
unlimited), three services (hourly, fixed, recurring) and two price lists with
four items.

`botproducts::fixtures::scoped_sample_catalog(branch_id, org_id, bot_id)`
remaps every row id and reference deterministically from the branch id, so the
same branch always gets the same ids and different branches never collide.
`seed_sample_catalog(conn, branch_id, org_id, bot_id)` inserts the scoped rows
with `ON CONFLICT DO NOTHING`: a rerun skips existing rows and leaves operator
edits untouched.

---

## Localization

Catalog, form, category, price-list and stock labels/errors use the products
locale fragments (`botlib/locales/<locale>/products.ftl` plus existing product
keys in `ui-business.ftl` and `errors.ftl`) in all ten locale catalogs. Server
fragments localize user-facing labels and validation errors from the request
locale; API errors include a stable `code`, translated `message` and optional
`field`.

---

## Integration with Billing

Products integrate with the billing system:

1. **Quote Line Items** - Add products/services to quotes
2. **Invoice Line Items** - Products appear on invoices
3. **Price List Selection** - Choose appropriate price list per quote/invoice
4. **Automatic Pricing** - Prices pulled from selected price list

---

## Best Practices

### Catalog Management

1. **Use clear names** - Make products easily identifiable
2. **Complete descriptions** - Include all relevant details
3. **Assign SKUs** - Use consistent SKU naming conventions
4. **Categorize properly** - Assign appropriate categories

### Pricing Strategy

1. **Multiple price lists** - Create lists for different markets/customers
2. **Set validity dates** - Use date ranges for promotional pricing
3. **Mark defaults** - Designate default price list per currency
4. **Review regularly** - Update pricing as needed

### Service Offerings

1. **Define scope** - Clear descriptions prevent misunderstandings
2. **Set appropriate units** - Choose billing units that match delivery
3. **Track utilization** - Monitor which services sell best

---

## Multi-Currency Support

Price lists support multiple currencies:

| Currency | Code |
|----------|------|
| US Dollar | USD |
| Euro | EUR |
| Brazilian Real | BRL |
| British Pound | GBP |

Create separate price lists for each currency you operate in.

---

## See Also

- [CRM](./crm.md) — Add products to opportunities
- [Billing](./billing.md) — Include products in invoices and quotes
- [Analytics](./analytics.md) — Product performance reports