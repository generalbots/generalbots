use super::*;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Double, Integer, Jsonb, Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

/// What `enable` did, per pack.
pub struct EnableReport {
    pub run_id: Uuid,
    pub enabled: Vec<(String, usize)>,
    pub skipped: Vec<(String, String)>,
}

/// KYC creates its certificate table from the fixture's idempotent schema
/// initializer; every other declared table must exist before a pack starts.
pub(super) fn table_required_before_seed(module: &str, table: &str) -> bool {
    module != "kyc" || table != "identity_certificates"
}

/// Enable every pack whose tables exist. A pack with a missing table is
/// skipped as a whole: partially seeding a module would leave a confusing
/// half-state, and the operator sees the exact missing dependency.
pub fn enable(
    conn: &mut PgConnection,
    scope: &PackScope,
    actor: &str,
) -> Result<EnableReport, String> {
    let run = super::store::ensure_run(conn, scope.branch_id, actor)?;
    let mut enabled = Vec::new();
    let mut skipped = Vec::new();

    for module in MODULES {
        if let Err(error) = super::pos_pack::prepare_schema(conn, module.name) {
            skipped.push((module.name.to_string(), error));
            continue;
        }
        let missing: Vec<&str> = module
            .tables
            .iter()
            .copied()
            .filter(|table| table_required_before_seed(module.name, table))
            .filter(|table| !super::store::table_exists(conn, table))
            .collect();
        if !missing.is_empty() {
            skipped.push((
                module.name.to_string(),
                format!("missing table(s): {}", missing.join(", ")),
            ));
            continue;
        }
        match seed_module(conn, scope, run, module.name) {
            Ok(rows) => enabled.push((module.name.to_string(), rows)),
            Err(error) => skipped.push((module.name.to_string(), error)),
        }
    }

    Ok(EnableReport {
        run_id: run,
        enabled,
        skipped,
    })
}

pub(super) fn seed_module(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
) -> Result<usize, String> {
    // A module includes its base rows, extras and ledger. Settings and the CLI
    // can call this without an outer transaction. Overlays use a savepoint.
    super::common::atomic(conn, |conn| match module {
        "pos" => seed_pos(conn, scope, run),
        "products" => {
            let base = seed_products(conn, scope, run)?;
            let extra = super::common::seed_products_extra(conn, scope, run)?;
            Ok(base + extra)
        }
        "hr" => {
            let base = super::common::seed(conn, scope, run, "hr")?;
            let fixture = bottimeclock::seed_timeclock_fixture(
                conn,
                &bottimeclock::FixtureScope::new(scope.branch_id, scope.bot_id, scope.user_id),
            )
            .map_err(|error| format!("timeclock fixture: {error}"))?;
            for row in &fixture.rows {
                super::store::record_object(conn, run, scope.branch_id, "hr", row.table, row.id)?;
            }
            Ok(base + fixture.rows.len())
        }
        "people" => {
            let base = seed_people(conn, scope, run)?;
            let extra = super::common::seed_people_extra(conn, scope, run)?;
            Ok(base + extra)
        }
        "calendar" => {
            let base = seed_calendar(conn, scope, run)?;
            let extra = super::common::seed_calendar_extra(conn, scope, run)?;
            Ok(base + extra)
        }
        "tickets" => seed_tickets(conn, scope, run),
        "billing" => {
            let base = seed_billing(conn, scope, run)?;
            let extra = super::common::seed_billing_extra(conn, scope, run)?;
            Ok(base + extra)
        }
        other => super::common::seed(conn, scope, run, other),
    })
}

fn seed_pos(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let goods = [
        ("latte", "LATTE", "Sample Latte", 4.50_f64, 40_i64),
        (
            "croissant",
            "CROISSANT",
            "Sample Croissant",
            3.25_f64,
            25_i64,
        ),
        (
            "beans",
            "BEANS",
            "Sample Coffee Beans 1kg",
            18.00_f64,
            12_i64,
        ),
    ];

    let mut product_ids = Vec::new();
    for (key, code, name, price, stock) in goods {
        let id = row_id(branch, "pos", key);
        product_ids.push(id);
        sql_query(
            "INSERT INTO pos_products \
             (id, sku, name, price, stock, category, active, created_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, 'sample', true, NOW(), $6) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Text, _>(format!("{MARKER}-{suffix}-{code}"))
        .bind::<Text, _>(name)
        .bind::<Double, _>(price)
        .bind::<BigInt, _>(stock)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("pos product {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "pos", "pos_products", id)?;
    }

    let sale_id = row_id(branch, "pos", "order-1");
    let sale_items = json!([
        {"product_id": product_ids[0], "quantity": 2, "unit_price": "4.50"},
        {"product_id": product_ids[1], "quantity": 1, "unit_price": "3.25"},
    ]);
    sql_query(
        "INSERT INTO pos_orders \
         (id, items, total, status, payment_method, created_at, branch_id) \
         VALUES ($1, $2, 12.25, 'completed', 'sample-cash', NOW() - INTERVAL '2 hours', $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(sale_id)
    .bind::<Jsonb, _>(sale_items)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("pos sale: {e}"))?;
    super::store::record_object(conn, run, branch, "pos", "pos_orders", sale_id)?;

    let returned_id = row_id(branch, "pos", "order-return-1");
    let returned_items = json!([
        {"product_id": product_ids[0], "quantity": 1, "unit_price": "4.50"},
    ]);
    sql_query(
        "INSERT INTO pos_orders \
         (id, items, total, status, payment_method, created_at, branch_id) \
         VALUES ($1, $2, -4.50, 'returned', 'sample-return', NOW() - INTERVAL '1 hour', $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(returned_id)
    .bind::<Jsonb, _>(returned_items)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("pos return: {e}"))?;
    super::store::record_object(conn, run, branch, "pos", "pos_orders", returned_id)?;

    Ok(product_ids.len() + 2)
}

fn seed_products(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let catalog = [
        ("catalog-latte", "LATTE", "Sample Latte", 4.50_f64, 40_i32),
        (
            "catalog-croissant",
            "CROISSANT",
            "Sample Croissant",
            3.25_f64,
            25_i32,
        ),
        (
            "catalog-beans",
            "BEANS",
            "Sample Coffee Beans 1kg",
            18.00_f64,
            12_i32,
        ),
    ];

    let mut product_ids = Vec::new();
    for (key, code, name, price, stock) in catalog {
        let id = row_id(branch, "products", key);
        product_ids.push(id);
        sql_query(
            "INSERT INTO products \
             (id, org_id, bot_id, sku, name, description, category, product_type, price, cost, \
              currency, tax_rate, unit, stock_quantity, low_stock_threshold, is_active, \
              images, attributes, created_at, updated_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, 'Sample catalog item', 'sample', 'product', \
                     $6, $6, 'BRL', 0, 'unit', $7, 5, true, \
                     '{}'::jsonb, '{}'::jsonb, NOW(), NOW(), $8) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<Text, _>(format!("{MARKER}-{suffix}-{code}"))
        .bind::<Text, _>(name)
        .bind::<Double, _>(price)
        .bind::<Integer, _>(stock)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("product {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "products", "products", id)?;
    }

    let list_id = row_id(branch, "products", "price-list");
    sql_query(
        "INSERT INTO product_price_lists \
         (id, bot_id, name, currency, is_default, valid_from, valid_until, created_at, branch_id) \
         VALUES ($1, $2, 'Sample Retail', 'BRL', true, NULL, NULL, NOW(), $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(list_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|e| format!("price list: {e}"))?;
    super::store::record_object(
        conn,
        run,
        branch,
        "products",
        "product_price_lists",
        list_id,
    )?;

    let mut variation_ids = Vec::new();
    for (index, product_id) in product_ids.iter().take(2).enumerate() {
        let id = row_id(branch, "products", &format!("variation-{}", index + 1));
        variation_ids.push(Some(id));
        sql_query(
            "INSERT INTO product_variations \
             (id, bot_id, product_id, sku, name, attributes, price, cost_price, barcode, \
              weight, is_active, created_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, '{}'::jsonb, 0, 0, NULL, NULL, true, NOW(), $6) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(*product_id)
        .bind::<Text, _>(format!("{MARKER}-{suffix}-VAR{}", index + 1))
        .bind::<Text, _>(format!("Sample variation {}", index + 1))
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("variation {index}: {e}"))?;
        super::store::record_object(conn, run, branch, "products", "product_variations", id)?;
    }
    variation_ids.resize(product_ids.len(), None);

    for (index, product_id) in product_ids.iter().enumerate() {
        let stock_id = row_id(branch, "products", &format!("stock-{}", index + 1));
        sql_query(
            "INSERT INTO product_stock \
             (id, bot_id, product_id, variation_id, branch_id, quantity, reserved, \
              reorder_point, updated_at) \
             VALUES ($1, $2, $3, $4, $5, 20, 0, 5, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(stock_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(*product_id)
        .bind::<diesel::sql_types::Nullable<SqlUuid>, _>(variation_ids[index])
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("stock {index}: {e}"))?;
        super::store::record_object(conn, run, branch, "products", "product_stock", stock_id)?;

        let price_id = row_id(branch, "products", &format!("price-{}", index + 1));
        sql_query(
            "INSERT INTO product_prices \
             (id, price_list_id, product_id, variation_id, price, min_quantity) \
             VALUES ($1, $2, $3, $4, 4.50, 1) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(price_id)
        .bind::<SqlUuid, _>(list_id)
        .bind::<SqlUuid, _>(*product_id)
        .bind::<diesel::sql_types::Nullable<SqlUuid>, _>(variation_ids[index])
        .execute(conn)
        .map_err(|e| format!("price {index}: {e}"))?;
        super::store::record_object(conn, run, branch, "products", "product_prices", price_id)?;
    }

    Ok(12)
}

fn seed_people(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let people = [
        (
            "customer-1",
            "Ana",
            "Sample",
            "ana.sample@example.com",
            "Sample1 Company",
        ),
        (
            "customer-2",
            "Bruno",
            "Sample",
            "bruno.sample@example.com",
            "Sample2 Company",
        ),
        (
            "customer-3",
            "Carla",
            "Sample",
            "carla.sample@example.com",
            "Sample3 Company",
        ),
    ];
    for (key, first, last, email, company) in people {
        let id = row_id(branch, "people", key);
        sql_query(
            "INSERT INTO xrm_contacts \
             (id, org_id, bot_id, first_name, last_name, email, phone, company, status, \
              tags, branch_id, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, NULL, $7, 'active', \
                     ARRAY['gb-sample'], $8, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<Text, _>(first)
        .bind::<Text, _>(last)
        .bind::<Text, _>(email)
        .bind::<Text, _>(company)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(|e| format!("contact {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "people", "xrm_contacts", id)?;
    }
    Ok(3)
}

fn seed_calendar(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let calendar_id = row_id(branch, "calendar", "primary");
    sql_query(
        "INSERT INTO calendars \
         (id, org_id, bot_id, branch_id, owner_id, name, description, color, timezone, \
          is_primary, is_visible, is_shared, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'Sample Calendar', 'Demo events', NULL, 'UTC', \
                 true, true, false, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(calendar_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|e| format!("calendar: {e}"))?;
    super::store::record_object(conn, run, branch, "calendar", "calendars", calendar_id)?;

    let events = [
        ("event-1", "Sample standup", 1_i32),
        ("event-2", "Sample demo", 3_i32),
    ];
    for (key, title, days) in events {
        let id = row_id(branch, "calendar", key);
        sql_query(
            "INSERT INTO calendar_events \
             (id, org_id, bot_id, branch_id, calendar_id, owner_id, title, description, \
              location, start_time, end_time, all_day, status, visibility, busy_status, \
              reminders, attendees, metadata, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'Sample event', NULL, \
                     NOW() + ($8 || ' days')::interval, \
                     NOW() + ($8 || ' days')::interval + INTERVAL '1 hour', \
                     false, 'confirmed', 'private', 'busy', '[]'::jsonb, '[]'::jsonb, \
                     '{}'::jsonb, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(calendar_id)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(title)
        .bind::<Text, _>(days.to_string())
        .execute(conn)
        .map_err(|e| format!("event {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "calendar", "calendar_events", id)?;
    }
    Ok(3)
}

fn seed_tickets(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let mut rows = 0usize;

    for (key, name, description, sort_order) in [
        ("technical", "Technical", "Technical support", 1_i32),
        ("billing", "Billing", "Invoices and payments", 2),
        ("general", "General", "General customer support", 3),
        ("feature", "Feature Request", "Product feedback", 4),
    ] {
        let id = row_id(branch, "tickets", format!("category-{key}").as_str());
        sql_query(
            "INSERT INTO ticket_categories \
             (id, org_id, bot_id, branch_id, name, description, sort_order, is_active, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW()) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(name)
        .bind::<Text, _>(description)
        .bind::<Integer, _>(sort_order)
        .execute(conn)
        .map_err(|e| format!("ticket category {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_categories", id)?;
        rows += 1;
    }

    for (priority, first_response, resolution) in [
        ("urgent", 1_i32, 4_i32),
        ("high", 4, 24),
        ("normal", 8, 72),
        ("low", 24, 120),
    ] {
        let id = row_id(branch, "tickets", format!("sla-{priority}").as_str());
        sql_query(
            "INSERT INTO ticket_sla_policies \
             (id, org_id, bot_id, branch_id, name, priority, first_response_hours, \
              resolution_hours, business_hours_only, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false, true, NOW(), NOW()) \
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(format!("Sample {priority} SLA"))
        .bind::<Text, _>(priority)
        .bind::<Integer, _>(first_response)
        .bind::<Integer, _>(resolution)
        .execute(conn)
        .map_err(|e| format!("ticket SLA {priority}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_sla_policies", id)?;
        rows += 1;
    }

    for (key, title, content, shortcut) in [
        ("password", "Password reset steps", "Choose Forgot password and follow the emailed link.", "reset"),
        ("invoice", "Invoice correction", "The corrected invoice will be issued within one business day.", "invoice"),
        ("handoff", "Handoff summary", "This case is being handed to the next support tier.", "handoff"),
    ] {
        let id = row_id(branch, "tickets", format!("canned-{key}").as_str());
        sql_query(
            "INSERT INTO ticket_canned_responses \
             (id, org_id, bot_id, branch_id, title, content, shortcut, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW(), NOW()) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(title)
        .bind::<Text, _>(content)
        .bind::<Text, _>(shortcut)
        .execute(conn)
        .map_err(|e| format!("ticket canned response {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_canned_responses", id)?;
        rows += 1;
    }

    for (key, name, color) in [("vip", "VIP", "#7c3aed"), ("billing", "Billing", "#2563eb"), ("bug", "Bug", "#dc2626")] {
        let id = row_id(branch, "tickets", format!("tag-{key}").as_str());
        sql_query(
            "INSERT INTO ticket_tags \
             (id, org_id, bot_id, branch_id, name, color, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, NOW()) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(name)
        .bind::<Text, _>(color)
        .execute(conn)
        .map_err(|e| format!("ticket tag {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_tags", id)?;
        rows += 1;
    }

    for (key, title, body, category) in [
        ("reset-password", "How to reset a password", "Choose Forgot password and follow the emailed link.", "Account"),
        ("invoice-faq", "Understanding invoice corrections", "Corrections are issued when the billed plan differs from the subscription.", "Billing"),
    ] {
        let id = row_id(branch, "tickets", format!("kb-{key}").as_str());
        sql_query(
            "INSERT INTO ticket_kb_articles \
             (id, org_id, branch_id, title, body, category, tags, is_published, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, ARRAY['gb-sample'], true, NOW(), NOW()) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(title)
        .bind::<Text, _>(body)
        .bind::<Text, _>(category)
        .execute(conn)
        .map_err(|e| format!("ticket KB article {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_kb_articles", id)?;
        rows += 1;
    }

    let tickets = [
        ("ticket-1", "SAMPLE-1", "Sample password reset", "open"),
        ("ticket-2", "SAMPLE-2", "Sample invoice question", "pending"),
    ];
    for (key, number, subject, status) in tickets {
        let id = row_id(branch, "tickets", key);
        sql_query(
            "INSERT INTO support_tickets \
             (id, org_id, bot_id, branch_id, ticket_number, subject, description, status, \
              priority, category, source, requester_email, requester_name, tags, \
              custom_fields, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 'Sample support ticket', $7, \
                     'normal', 'sample', 'sample', 'customer@example.com', 'Sample Customer', \
                     ARRAY['gb-sample'], '{}'::jsonb, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(format!("{number}-{suffix}"))
        .bind::<Text, _>(subject)
        .bind::<Text, _>(status)
        .execute(conn)
        .map_err(|e| format!("ticket {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "support_tickets", id)?;
        rows += 1;
    }

    let first_ticket = row_id(branch, "tickets", "ticket-1");
    for (key, content, internal) in [
        ("comment-reply", "Thanks for reaching out. We are checking the issue now.", false),
        ("comment-note", "Internal note: reproduced on staging.", true),
    ] {
        let id = row_id(branch, "tickets", key);
        sql_query(
            "INSERT INTO ticket_comments \
             (id, ticket_id, author_name, content, is_internal, attachments, created_at) \
             VALUES ($1, $2, 'Sample Agent', $3, $4, '[]'::jsonb, NOW()) ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(first_ticket)
        .bind::<Text, _>(content)
        .bind::<diesel::sql_types::Bool, _>(internal)
        .execute(conn)
        .map_err(|e| format!("ticket comment {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "tickets", "ticket_comments", id)?;
        rows += 1;
    }
    Ok(rows)
}

fn seed_billing(conn: &mut PgConnection, scope: &PackScope, run: Uuid) -> Result<usize, String> {
    let branch = scope.branch_id;
    let suffix = branch_suffix(branch);
    let invoice_id = row_id(branch, "billing", "invoice-1");
    sql_query(
        "INSERT INTO billing_invoices \
         (id, org_id, bot_id, branch_id, invoice_number, customer_id, customer_name, customer_email, \
          status, issue_date, due_date, subtotal, tax_rate, tax_amount, discount_percent, \
          discount_amount, total, amount_paid, amount_due, currency, notes, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NULL, 'Sample Customer', 'customer@example.com', \
                 'draft', CURRENT_DATE, CURRENT_DATE + 30, \
                 12.25, 0, 0, 0, 0, 12.25, 0, 12.25, 'BRL', 'Sample invoice: no payment is recorded', \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(invoice_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(format!("SAMPLE-INV-{suffix}"))
    .execute(conn)
    .map_err(|e| format!("invoice: {e}"))?;
    super::store::record_object(conn, run, branch, "billing", "billing_invoices", invoice_id)?;

    let lines = [
        ("invoice-1-line-1", "Sample Latte", 2_i32, 4.50_f64),
        ("invoice-1-line-2", "Sample Croissant", 1_i32, 3.25_f64),
    ];
    for (key, description, quantity, unit_price) in lines {
        let id = row_id(branch, "billing", key);
        sql_query(
            "INSERT INTO billing_invoice_items \
             (id, invoice_id, product_id, description, quantity, unit_price, discount_percent, \
              tax_rate, amount, sort_order, created_at) \
             VALUES ($1, $2, NULL, $3, $4, $5, 0, 0, $6, $7, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(invoice_id)
        .bind::<Text, _>(description)
        .bind::<Integer, _>(quantity)
        .bind::<Double, _>(unit_price)
        .bind::<Double, _>(unit_price * f64::from(quantity))
        .bind::<Integer, _>(quantity - 1)
        .execute(conn)
        .map_err(|e| format!("invoice line {key}: {e}"))?;
        super::store::record_object(conn, run, branch, "billing", "billing_invoice_items", id)?;
    }
    Ok(3)
}
