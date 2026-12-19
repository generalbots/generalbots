//! Migration of sensitive bot config keys from `bot_configuration` to Vault.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SENSITIVE_PATTERNS: [&str; 12] = [
    "key",
    "token",
    "password",
    "passwd",
    "secret",
    "auth",
    "credential",
    "private",
    "cert",
    "certificate",
    "api_key",
    "apikey",
];
const ZERO_UUID: &str = "00000000-0000-0000-0000-000000000000";
const REPORT_PATH: &str = "/tmp/migrate_bot_config_vault_report.txt";

pub fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    SENSITIVE_PATTERNS
        .iter()
        .any(|pattern| lower.contains(pattern))
}

fn env_or_exit(name: &str) -> String {
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => value,
        _ => {
            println!("ERROR: {name} not set");
            std::process::exit(1);
        }
    }
}

fn run_command(
    program: &str,
    args: &[String],
    timeout_secs: u64,
) -> Result<(i32, String, String), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    });
    let err_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    });
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut timed_out = false;
    let mut code = -1i32;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                code = status.code().unwrap_or(-1);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    }
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    if timed_out {
        return Err(format!("timed out after {timeout_secs} seconds"));
    }
    Ok((
        code,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    ))
}

fn vault_curl(method: &str, path: &str, data: Option<&Value>) -> Option<Value> {
    let vault_addr = env_or_exit("VAULT_ADDR");
    let vault_token = env_or_exit("VAULT_TOKEN");
    let ca_cert = std::env::var("VAULT_CACERT").unwrap_or_default();
    let url = format!("{vault_addr}/v1/{path}");
    let mut args: Vec<String> = vec!["-sf".to_string()];
    if !ca_cert.is_empty() && Path::new(&ca_cert).exists() {
        args.push("--cacert".to_string());
        args.push(ca_cert);
    } else {
        args.push("-k".to_string());
    }
    args.push("-H".to_string());
    args.push(format!("X-Vault-Token: {vault_token}"));
    match method {
        "GET" => args.push(url),
        "PUT" => {
            let body = match data {
                Some(value) => serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()),
                None => "null".to_string(),
            };
            args.push("-X".to_string());
            args.push("PUT".to_string());
            args.push("--data".to_string());
            args.push(body);
            args.push(url);
        }
        "DELETE" => {
            args.push("-X".to_string());
            args.push("DELETE".to_string());
            args.push(url);
        }
        _ => return None,
    }
    let (code, stdout, stderr) = match run_command("curl", &args, 30) {
        Ok(result) => result,
        Err(error) => {
            println!("  curl failed: {error}");
            return None;
        }
    };
    if code != 0 {
        println!("  curl failed: {}", stderr.trim());
        return None;
    }
    serde_json::from_str(&stdout).ok()
}

fn vault_health() -> bool {
    vault_curl("GET", "sys/health", None).is_some()
}

fn vault_get_secret(path: &str) -> Option<Map<String, Value>> {
    let result = vault_curl("GET", &format!("secret/data/{path}"), None)?;
    let data = result.get("data")?.as_object()?;
    data.get("data")?.as_object().cloned()
}

fn vault_put_secret(path: &str, data: &Map<String, Value>) -> bool {
    let payload = json!({"data": Value::Object(data.clone())});
    vault_curl("PUT", &format!("secret/data/{path}"), Some(&payload)).is_some()
}

fn psql_run(uri: &str, sql: &str, single_transaction: bool) -> Result<String, String> {
    let mut args: Vec<String> = vec![
        "-X".to_string(),
        "-q".to_string(),
        "-A".to_string(),
        "-t".to_string(),
        "-v".to_string(),
        "ON_ERROR_STOP=1".to_string(),
    ];
    if single_transaction {
        args.push("-1".to_string());
    }
    args.push("-c".to_string());
    args.push(sql.to_string());
    args.push(uri.to_string());
    let (code, stdout, stderr) = run_command("psql", &args, 120)?;
    if code != 0 {
        let message = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        return Err(message);
    }
    Ok(stdout)
}

fn escape_sql(text: &str) -> String {
    text.replace('\'', "''")
}

fn get_bot_identity(uri: &str, bot_id: &str) -> (String, String) {
    if bot_id == ZERO_UUID {
        return (bot_id.to_string(), bot_id.to_string());
    }
    let sql = format!(
        "SELECT org_id::text, branch_id::text FROM bots WHERE id = '{}'",
        escape_sql(bot_id)
    );
    match psql_run(uri, &sql, false) {
        Ok(output) => {
            let trimmed = output.trim();
            if trimmed.is_empty() {
                (ZERO_UUID.to_string(), ZERO_UUID.to_string())
            } else if let Some((org, branch)) = trimmed.lines().next().unwrap_or("").split_once('|') {
                (org.to_string(), branch.to_string())
            } else {
                (ZERO_UUID.to_string(), ZERO_UUID.to_string())
            }
        }
        Err(error) => {
            println!("  WARNING: failed to resolve bot {bot_id}: {error}");
            (ZERO_UUID.to_string(), ZERO_UUID.to_string())
        }
    }
}

fn secret_field(secret: &Map<String, Value>, key: &str, default: &str) -> String {
    match secret.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => default.to_string(),
        Some(other) => crate::util::py_display(other),
    }
}

fn timestamp_now() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = duration.as_secs();
    let days = (total_secs / 86_400) as i64;
    let rem = total_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let micros = duration.subsec_micros();
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{micros:06}")
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn run() -> i32 {
    println!("{}", "=".repeat(60));
    println!("Bot Config Migration: bot_configuration → Vault");
    println!("{}", "=".repeat(60));

    println!("\n[1/5] Checking Vault connectivity...");
    let vault_ok = if !vault_health() {
        println!("  Vault is NOT reachable. Make sure VAULT_ADDR and VAULT_TOKEN are set.");
        println!("  Script will continue and save report — run again when Vault is up.");
        false
    } else {
        println!("  Vault is reachable!");
        true
    };

    println!("\n[2/5] Reading database credentials from Vault...");
    let db_secret = match vault_get_secret("gbo/tables") {
        Some(secret) => secret,
        None => {
            println!("  ERROR: Could not read DB credentials from Vault at secret/gbo/tables");
            return 1;
        }
    };
    let db_host = secret_field(&db_secret, "host", "localhost");
    let db_port = secret_field(&db_secret, "port", "5432");
    let db_name = secret_field(&db_secret, "database", "botserver");
    let db_user = secret_field(&db_secret, "username", "postgres");
    let db_pass = secret_field(&db_secret, "password", "postgres");
    let db_url = format!("postgresql://{db_user}:{db_pass}@{db_host}:{db_port}/{db_name}");
    if let Err(error) = psql_run(&db_url, "SELECT 1", false) {
        println!("  ERROR: Cannot connect to database: {error}");
        return 1;
    }
    println!("  Connected to {db_host}:{db_port}/{db_name} as {db_user}");

    println!("\n[3/5] Searching for sensitive keys in bot_configuration...");
    let like_clauses: Vec<String> = SENSITIVE_PATTERNS
        .iter()
        .map(|pattern| format!("lower(config_key) LIKE '%{pattern}%'"))
        .collect();
    let query = format!(
        "SELECT COALESCE(json_agg(json_build_array(bot_id, config_key, config_value) ORDER BY bot_id, config_key), '[]') FROM (SELECT bot_id::text AS bot_id, config_key, config_value FROM bot_configuration WHERE {}) t",
        like_clauses.join(" OR ")
    );
    let rows_json = match psql_run(&db_url, &query, false) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let parsed: Value = match serde_json::from_str(rows_json.trim()) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid query result: {error}");
            return 1;
        }
    };
    let rows = parsed.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        println!("  No sensitive keys found in bot_configuration. Nothing to migrate.");
        return 0;
    }
    println!("  Found {} sensitive key-value pairs.", rows.len());

    println!("\n[4/5] Grouping by bot and resolving org/branch...");
    let mut groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for row in &rows {
        let Some(items) = row.as_array() else {
            continue;
        };
        let bot_id = items.first().and_then(Value::as_str).unwrap_or("").to_string();
        let config_key = items.get(1).and_then(Value::as_str).unwrap_or("").to_string();
        let raw_value = match items.get(2) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => crate::util::py_display(other),
        };
        let val = raw_value.trim().to_string();
        let lower = val.to_lowercase();
        if val.is_empty() || lower == "none" || lower == "null" || lower == "n/a" {
            continue;
        }
        groups
            .entry(bot_id)
            .or_default()
            .insert(config_key, val);
    }
    println!("  Grouped into {} bot(s):", groups.len());
    for (bot_id, config_data) in &groups {
        let keys: Vec<&String> = config_data.keys().collect();
        let display = format!("{}...", bot_id.chars().take(8).collect::<String>());
        let preview: Vec<String> = keys.iter().take(3).map(|key| key.to_string()).collect();
        let suffix = if keys.len() > 3 { "..." } else { "" };
        println!(
            "    bot {display}: {} key(s) — {}{suffix}",
            keys.len(),
            preview.join(", ")
        );
    }

    println!("\n[5/5] Writing to Vault...");
    let mut migrated_count = 0usize;
    let mut failed_count = 0usize;
    let mut vault_paths_written: Vec<String> = Vec::new();
    for (bot_id, config_data) in &groups {
        let (org_id, branch_id) = get_bot_identity(&db_url, bot_id);
        let vault_path = format!("gbo/bot/{org_id}/{branch_id}/{bot_id}");
        let display = format!("{}...", bot_id.chars().take(8).collect::<String>());
        if vault_ok {
            let mut existing = vault_get_secret(&vault_path).unwrap_or_default();
            for (key, value) in config_data {
                existing.insert(key.clone(), json!(value));
            }
            if vault_put_secret(&vault_path, &existing) {
                vault_paths_written.push(vault_path.clone());
                migrated_count += config_data.len();
                println!(
                    "  ✅ bot {display} → {vault_path} ({} keys)",
                    config_data.len()
                );
            } else {
                failed_count += config_data.len();
                println!("  ❌ bot {display} → FAILED");
            }
        } else {
            println!(
                "  📋 DRY-RUN bot {display} → {vault_path} ({} keys)",
                config_data.len()
            );
            vault_paths_written.push(format!("[DRY-RUN] {vault_path}"));
        }
    }

    println!();
    if vault_ok && migrated_count > 0 && failed_count == 0 {
        print!("  Delete {migrated_count} migrated rows from bot_configuration? [y/N]: ");
        let _ = std::io::stdout().flush();
        let mut confirm = String::new();
        let _ = std::io::stdin().read_line(&mut confirm);
        let answer = confirm.trim_end_matches(&['\r', '\n'][..]).to_lowercase();
        if answer == "y" {
            let mut statements: Vec<String> = Vec::new();
            for (bid, keys) in &groups {
                for key in keys.keys() {
                    statements.push(format!(
                        "DELETE FROM bot_configuration WHERE bot_id = '{}'::uuid AND config_key = '{}'",
                        escape_sql(bid),
                        escape_sql(key)
                    ));
                }
            }
            if let Err(error) = psql_run(&db_url, &statements.join("; "), true) {
                eprintln!("{error}");
                return 1;
            }
            println!("  ✅ Deleted {migrated_count} rows from bot_configuration");
        } else {
            println!("  Skipped deletion. Rows remain in bot_configuration.");
        }
    } else if vault_ok && failed_count > 0 {
        println!("  ⚠️  {failed_count} key(s) failed to write. Not deleting anything.");
    } else {
        println!("  📋 DRY-RUN complete. No data was written or deleted.");
    }

    println!();
    println!("{}", "=".repeat(60));
    println!("SUMMARY");
    println!("{}", "=".repeat(60));
    println!("  Total sensitive key-value pairs found:  {}", rows.len());
    println!("  Grouped into bots:                     {}", groups.len());
    if vault_ok {
        println!("  Successfully written to Vault:         {migrated_count}");
        println!("  Failed:                                {failed_count}");
    } else {
        println!(
            "  DRY-RUN (Vault not available):         {} keys ready",
            rows.len()
        );
    }
    println!("  Vault path pattern:                     gbo/bot/{{org}}/{{branch}}/{{bot}}");

    let mut report = String::new();
    report.push_str(&format!("Migration Report - {}\n", timestamp_now()));
    report.push_str(&format!("{}\n", "=".repeat(60)));
    for path in &vault_paths_written {
        report.push_str(path);
        report.push('\n');
    }
    if let Err(error) = std::fs::write(REPORT_PATH, report) {
        eprintln!("{error}");
        return 1;
    }
    println!("\n  Report saved to: {REPORT_PATH}");
    0
}
