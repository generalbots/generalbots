use botbasic_types::UserSession;
use botbasic_types::BasicRuntime;
use botbasic_core::utils;
use diesel::prelude::*;
use diesel::sql_types::{Integer, Text};
use log::trace;
use rhai::{Dynamic, Engine};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

#[derive(QueryableByName)]
struct JsonRow {
    #[diesel(sql_type = Text)]
    row_data: String,
}

pub fn register_products_keywords(state: Arc<dyn BasicRuntime>, _user: UserSession, engine: &mut Engine) {
    let state = &state;
    let connection = state.db_pool().clone();

    engine.register_fn("PRODUCTS", {
        let conn = connection.clone();
        move || -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("PRODUCTS db error: {e}");
                    return Dynamic::from(rhai::Array::new());
                }
            };

            match get_all_products(&mut binding) {
                Ok(products) => utils::json_value_to_dynamic(&products),
                Err(e) => {
                    log::error!("PRODUCTS error: {e}");
                    Dynamic::from(rhai::Array::new())
                }
            }
        }
    });

    engine.register_fn("products", {
        let conn = connection.clone();
        move || -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("products db error: {e}");
                    return Dynamic::from(rhai::Array::new());
                }
            };

            match get_all_products(&mut binding) {
                Ok(products) => utils::json_value_to_dynamic(&products),
                Err(e) => {
                    log::error!("products error: {e}");
                    Dynamic::from(rhai::Array::new())
                }
            }
        }
    });

    engine.register_fn("PRODUCT", {
        let conn = connection.clone();
        move |id: i64| -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("PRODUCT db error: {e}");
                    return Dynamic::UNIT;
                }
            };

            match get_product_by_id(&mut binding, id) {
                Ok(Some(product)) => utils::json_value_to_dynamic(&product),
                Ok(None) => Dynamic::UNIT,
                Err(e) => {
                    log::error!("PRODUCT error: {e}");
                    Dynamic::UNIT
                }
            }
        }
    });

    engine.register_fn("product", {
        let conn = connection.clone();
        move |id: i64| -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("product db error: {e}");
                    return Dynamic::UNIT;
                }
            };

            match get_product_by_id(&mut binding, id) {
                Ok(Some(product)) => utils::json_value_to_dynamic(&product),
                Ok(None) => Dynamic::UNIT,
                Err(e) => {
                    log::error!("product error: {e}");
                    Dynamic::UNIT
                }
            }
        }
    });

    let registered = engine
        .register_custom_syntax(
            ["SEARCH", "PRODUCTS", "$expr$", ",", "$expr$"],
            false,
            {
                let conn = connection.clone();
                move |context, inputs| {
                    let query = context.eval_expression_tree(&inputs[0])?;
                    let limit = context.eval_expression_tree(&inputs[1])?;

                    let mut binding = conn.get().map_err(|e| format!("DB error: {e}"))?;
                    let query_str = query.to_string();
                    let limit_val = limit.as_int().unwrap_or(10) as i32;

                    let result = search_products(&mut binding, &query_str, limit_val)
                        .map_err(|e| format!("Search error: {e}"))?;

                    Ok(utils::json_value_to_dynamic(&result))
                }
            },
        );
    if let Err(e) = registered {
        log::error!("Failed to register PRODUCTS SEARCH syntax: {e}");
    }

    let registered = engine
        .register_custom_syntax(["SEARCH", "PRODUCTS", "$expr$"], false, {
            let conn = connection.clone();
            move |context, inputs| {
                let query = context.eval_expression_tree(&inputs[0])?;

                let mut binding = conn.get().map_err(|e| format!("DB error: {e}"))?;
                let query_str = query.to_string();

                let result = search_products(&mut binding, &query_str, 10)
                    .map_err(|e| format!("Search error: {e}"))?;

                Ok(utils::json_value_to_dynamic(&result))
            }
        });
    if let Err(e) = registered {
        log::error!("Failed to register SEARCH PRODUCTS syntax: {e}");
    }

    engine.register_fn("SEARCH_PRODUCTS", {
        let conn = connection.clone();
        move |query: String, limit: i64| -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("SEARCH_PRODUCTS db error: {e}");
                    return Dynamic::from(rhai::Array::new());
                }
            };

            match search_products(&mut binding, &query, limit as i32) {
                Ok(products) => utils::json_value_to_dynamic(&products),
                Err(e) => {
                    log::error!("SEARCH_PRODUCTS error: {e}");
                    Dynamic::from(rhai::Array::new())
                }
            }
        }
    });

    engine.register_fn("search_products", {
        let conn = connection.clone();
        move |query: String, limit: i64| -> Dynamic {
            let mut binding = match conn.get() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("search_products db error: {e}");
                    return Dynamic::from(rhai::Array::new());
                }
            };

            match search_products(&mut binding, &query, limit as i32) {
                Ok(products) => utils::json_value_to_dynamic(&products),
                Err(e) => {
                    log::error!("search_products error: {e}");
                    Dynamic::from(rhai::Array::new())
                }
            }
        }
    });

    let state_barcode = state.clone();
    let user_barcode = _user.clone();
    let registered_barcode = engine
        .register_custom_syntax(["SCAN", "BARCODE", "$expr$"], false, {
            move |context, inputs| {
                let image_path = context.eval_expression_tree(&inputs[0])?.to_string();
                trace!("SCAN BARCODE: {}", image_path);

                let state_clone = state_barcode.clone();
                let bot_id = user_barcode.bot_id;

                let (tx, rx) = std::sync::mpsc::channel();

                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build();

                    let send_err = if let Ok(rt) = rt {
                        let result = rt.block_on(async move {
                            scan_barcode(state_clone, &bot_id, &image_path).await
                        });
                        tx.send(result).err()
                    } else {
                        tx.send(Err("Failed to build runtime".into())).err()
                    };

                    if send_err.is_some() {
                        log::error!("Failed to send SCAN BARCODE result");
                    }
                });

                match rx.recv_timeout(Duration::from_secs(30)) {
                    Ok(Ok(result)) => Ok(utils::json_value_to_dynamic(&result)),
                    Ok(Err(e)) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        e.to_string().into(),
                        rhai::Position::NONE,
                    ))),
                    Err(_) => Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                        "SCAN BARCODE timed out".into(),
                        rhai::Position::NONE,
                    ))),
                }
            }
        });
    if let Err(e) = registered_barcode {
        log::error!("Failed to register SCAN BARCODE syntax: {e}");
    }

    engine.register_fn("SCAN_BARCODE", {
        let state_clone = state.clone();
        let bot_id = _user.bot_id;
        move |image_path: String| -> Dynamic {
            let state_for_task = state_clone.clone();
            let (tx, rx) = std::sync::mpsc::channel();

            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();

                if let Ok(rt) = rt {
                    let result = rt.block_on(async move {
                        scan_barcode(state_for_task, &bot_id, &image_path).await
                    });
                    if let Err(e) = tx.send(result) {
                        log::warn!("Barcode scan worker: failed to send result over channel: {e}");
                    }
                }
            });

            match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(Ok(result)) => utils::json_value_to_dynamic(&result),
                _ => Dynamic::UNIT,
            }
        }
    });
}

fn get_all_products(conn: &mut diesel::PgConnection) -> Result<Value, String> {
    trace!("get_all_products");

    let bot_id = if let Ok(v) = std::env::var("DEFAULT_BOT_ID") {
        uuid::Uuid::parse_str(&v).unwrap_or_else(|_| uuid::Uuid::nil())
    } else {
        uuid::Uuid::nil()
    };

    let query = r#"
        SELECT row_to_json(p)::text as row_data
        FROM products p
        WHERE p.bot_id = $1 AND p.is_active = true
        ORDER BY p.name
        LIMIT 100
    "#;

    let results: Vec<JsonRow> = diesel::sql_query(query)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .load(conn)
        .map_err(|e| e.to_string())?;

    let products: Vec<Value> = results
        .into_iter()
        .filter_map(|row| serde_json::from_str(&row.row_data).ok())
        .collect();

    Ok(json!(products))
}

fn get_product_by_id(conn: &mut diesel::PgConnection, id: i64) -> Result<Option<Value>, String> {
    trace!("get_product_by_id: {id}");

    let query = r#"
        SELECT row_to_json(p)::text as row_data
        FROM products p
        WHERE p.id = $1
        LIMIT 1
    "#;

    let uuid = uuid::Uuid::from_u64_pair(0, id as u64);

    let results: Vec<JsonRow> = diesel::sql_query(query)
        .bind::<diesel::sql_types::Uuid, _>(uuid)
        .load(conn)
        .map_err(|e| e.to_string())?;

    Ok(results
        .into_iter()
        .next()
        .and_then(|row| serde_json::from_str(&row.row_data).ok()))
}

async fn scan_barcode(
    state: Arc<dyn BasicRuntime>,
    bot_id: &uuid::Uuid,
    image_path: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    // #3238 — the endpoint is the installed BotModels service and the switch
    // is the Settings → Media toggle. The retired `botmodels-host` kept a
    // second instance on a per-bot key; the client now has one destination.
    let cfg = botcore::config::ConfigManager::new(state.db_pool().clone());
    let enabled = match cfg.get_config(bot_id, "botmodels-enabled", None) {
        Ok(value) if !value.trim().is_empty() => value.trim().eq_ignore_ascii_case("true"),
        _ => true,
    };
    if !enabled {
        return Err("BotModels is off in Settings → Media; the barcode scan was not sent".into());
    }
    let base = botcore::config::botmodels_base_url();
    let key = match botcoresecrets::resolve_blocking("BOTMODELS_API_KEY") {
        Ok(key) => key,
        Err(err) => {
            log::debug!("{err}");
            "starter".to_string()
        }
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let result = client
        .post(format!("{base}/api/barcode/scan"))
        .header("X-API-Key", &key)
        .json(&serde_json::json!({"image_path": image_path, "bot_id": bot_id.to_string()}))
        .send()
        .await?
        .text()
        .await?;

    Ok(serde_json::from_str(&result).unwrap_or(json!({"data": result})))
}

fn search_products(conn: &mut diesel::PgConnection, query: &str, limit: i32) -> Result<Value, String> {
    trace!("search_products: query={query}, limit={limit}");

    let bot_id = if let Ok(v) = std::env::var("DEFAULT_BOT_ID") {
        uuid::Uuid::parse_str(&v).unwrap_or_else(|_| uuid::Uuid::nil())
    } else {
        uuid::Uuid::nil()
    };
    let safe_query = query.replace('\'', "''");

    let sql = r#"
        SELECT row_to_json(p)::text as row_data
        FROM products p
        WHERE p.bot_id = $1
          AND p.is_active = true
          AND (
            p.name ILIKE '%' || $2 || '%'
            OR p.description ILIKE '%' || $2 || '%'
            OR p.sku ILIKE '%' || $2 || '%'
            OR p.brand ILIKE '%' || $2 || '%'
            OR p.category ILIKE '%' || $2 || '%'
          )
        ORDER BY
          CASE WHEN p.name ILIKE $2 || '%' THEN 0 ELSE 1 END,
          p.name
        LIMIT $3
    "#;

    let results: Vec<JsonRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<Text, _>(&safe_query)
        .bind::<Integer, _>(limit)
        .load(conn)
        .map_err(|e| e.to_string())?;

    let products: Vec<Value> = results
        .into_iter()
        .filter_map(|row| serde_json::from_str(&row.row_data).ok())
        .collect();

    Ok(json!(products))
}
