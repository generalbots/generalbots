use super::*;
use botcore::shared::utils::DbPool;
use botlib::traits::DriveRepository;
use diesel::prelude::*;
use uuid::Uuid;

const USAGE: &str = "usage: botserver sampledata <preview|enable|disable|status> \
[--branch <uuid>] [--actor <name>] [--overlay <name|all>]... [--yes] [--force]";

struct Options {
    command: String,
    branch_id: Uuid,
    actor: String,
    overlays: Vec<String>,
    yes: bool,
    force: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    // The split gateway appends its runtime flags to every subcommand.
    // Remove only that suffix before parsing values such as --actor.
    let args = match args {
        [rest @ .., console, role] if console == "--noconsole" && role == "--role=gateway" => rest,
        [rest @ .., role] if role == "--role=gateway" => rest,
        _ => args,
    };
    let mut options = Options {
        command: "status".to_string(),
        branch_id: SAMPLE_BRANCH_ID,
        actor: "cli".to_string(),
        overlays: Vec::new(),
        yes: false,
        force: false,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--branch" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--branch needs a UUID".to_string())?;
                options.branch_id = Uuid::parse_str(value)
                    .map_err(|_| format!("invalid --branch UUID {value:?}"))?;
                index += 2;
            }
            "--overlay" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("--overlay needs a name or all: {}", overlay_names()))?;
                for name in value.split(',').map(str::trim).filter(|name| !name.is_empty()) {
                    options.overlays.push(name.to_string());
                }
                index += 2;
            }
            "--actor" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--actor needs a value".to_string())?;
                options.actor = value.clone();
                index += 2;
            }
            "--yes" => {
                options.yes = true;
                index += 1;
            }
            "--force" => {
                options.force = true;
                index += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other}\n{USAGE}"));
            }
            other => {
                options.command = other.to_string();
                index += 1;
            }
        }
    }
    Ok(options)
}

/// Entry point used by `main_body` after migrations and the DB pool exist.
pub async fn run(
    args: &[String],
    pool: &DbPool,
    drive: Option<&dyn DriveRepository>,
) -> i32 {
    let options = match parse(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            eprintln!("sampledata: cannot acquire a DB connection: {error}");
            return 2;
        }
    };

    match options.command.as_str() {
        "preview" => preview(&mut conn, &options),
        "enable" => enable(&mut conn, &options, drive).await,
        "disable" => disable(&mut conn, &options),
        "status" => status(&mut conn, &options),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            0
        }
        other => {
            eprintln!("sampledata: unknown command {other}\n{USAGE}");
            2
        }
    }
}

fn preview(conn: &mut PgConnection, options: &Options) -> i32 {
    let scope = match preview_scope(conn, options.branch_id) {
        Ok(scope) => scope,
        Err(error) => {
            eprintln!("sampledata: {error}");
            return 1;
        }
    };
    let report = match super::store::status(conn, scope.branch_id) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("sampledata: {error}");
            return 1;
        }
    };
    println!("{BANNER}");
    println!("branch: {}", scope.branch_id);
    println!();
    println!("Common app pack (industry-neutral baseline):");
    println!(
        "{:<12} {:>6} {:>8}  {}",
        "module", "rows", "planned", "tables"
    );
    for module in MODULES {
        let rows = report
            .counts
            .iter()
            .find(|(name, _)| name == module.name)
            .map(|(_, count)| *count)
            .unwrap_or(0);
        println!(
            "{:<12} {:>6} {:>8}  {}",
            module.name,
            rows,
            module.planned_rows,
            module.tables.join(", ")
        );
    }
    println!();
    println!("UAT vertical overlays (delta rows composed over the common pack):");
    println!(
        "{:<24} {:>6} {:>8}  {}",
        "overlay", "rows", "planned", "tables"
    );
    for overlay in OVERLAYS {
        let rows = report
            .counts
            .iter()
            .find(|(name, _)| name == overlay.ledger_module)
            .map(|(_, count)| *count)
            .unwrap_or(0);
        println!(
            "{:<24} {:>6} {:>8}  {}",
            overlay.name,
            rows,
            overlay.planned_rows,
            overlay.tables.join(", ")
        );
    }
    println!();
    println!("Unsupported apps are listed, not silently ignored:");
    for pack in APP_INVENTORY {
        match pack.status {
            PackStatus::Supported => {}
            PackStatus::Blocked => println!(
                "  blocked      {:<16} {} ({})",
                pack.app, pack.reason, "no sample row is ever written"
            ),
            PackStatus::Unsupported => {
                let layer = classification_for(pack.app)
                    .map(|entry| entry.layer.label())
                    .unwrap_or("client_fixture");
                println!("  unsupported  {:<16} {:<16} {}", pack.app, layer, pack.reason);
            }
        }
    }
    println!();
    println!(
        "Enable with: botserver sampledata enable --branch {} --yes [--overlay all]",
        scope.branch_id
    );
    0
}

async fn enable(
    conn: &mut PgConnection,
    options: &Options,
    drive: Option<&dyn DriveRepository>,
) -> i32 {
    if !options.yes {
        println!("{BANNER}");
        println!(
            "Refusing to seed branch {} without --yes. Run `botserver sampledata preview \
             --branch {}` first.",
            options.branch_id, options.branch_id
        );
        return 2;
    }
    let scope = match resolve_scope(conn, options.branch_id) {
        Ok(scope) => scope,
        Err(error) => {
            eprintln!("sampledata: {error}");
            return 1;
        }
    };
    let mut report = match super::seed::enable(conn, &scope, &options.actor) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("sampledata: enable failed: {error}");
            return 1;
        }
    };
    let requested = requested_overlays(&options);
    for name in requested {
        match super::overlays::enable_overlay(conn, &scope, &name, &options.actor) {
            Ok(rows) => report
                .enabled
                .push((format!("overlay:{name}"), rows)),
            Err(error) => report
                .skipped
                .push((format!("overlay:{name}"), error)),
        }
    }
    if scope.branch_id == SAMPLE_BRANCH_ID
        && report.enabled.iter().any(|(module, _)| module == "office")
    {
        match drive {
            Some(drive) => match super::common::office::seed_objects(&scope, drive).await {
                Ok(()) => println!("  wrote Office fixture objects to Drive"),
                Err(error) => report.skipped.push(("office-bytes".to_string(), error)),
            },
            None => report.skipped.push((
                "office-bytes".to_string(),
                "Drive storage is unavailable; Office object bytes were not written".to_string(),
            )),
        }
    }
    if scope.branch_id == SAMPLE_BRANCH_ID
        && report.enabled.iter().any(|(module, _)| module == "meet")
    {
        let fixture_scope = crate::fixtures::FixtureScope {
            org_id: scope.org_id,
            branch_id: scope.branch_id,
            bot_id: scope.bot_id,
            user_id: scope.user_id,
        };
        match drive {
            Some(drive) => {
                match crate::fixtures::meet::seed_ready_media_object(&fixture_scope, drive).await {
                    Ok(()) => println!("  wrote Meet ready-media fixture object to Drive"),
                    Err(error) => report.skipped.push(("meet-media".to_string(), error)),
                }
            }
            None => report.skipped.push((
                "meet-media".to_string(),
                "Drive storage is unavailable; Meet ready-media object was not written".to_string(),
            )),
        }
    }
    println!("{BANNER}");
    println!(
        "enabled run {} on branch {} by {}",
        report.run_id, scope.branch_id, options.actor
    );
    for (module, rows) in &report.enabled {
        println!("  seeded {module:<12} {rows} rows");
    }
    for (module, reason) in &report.skipped {
        println!("  skipped {module:<12} {reason}");
    }
    println!(
        "Re-run is idempotent; disable with: botserver sampledata disable --branch {}",
        scope.branch_id
    );
    if report.skipped.is_empty() {
        0
    } else {
        1
    }
}

fn disable(conn: &mut PgConnection, options: &Options) -> i32 {
    let requested = requested_overlays(options);
    let report = if requested.is_empty() {
        match super::store::purge(conn, options.branch_id, options.force, &options.actor) {
            Ok(report) => report,
            Err(error) => {
                eprintln!("sampledata: disable failed: {error}");
                return 1;
            }
        }
    } else {
        let mut removed = 0usize;
        let mut skipped = Vec::new();
        for name in requested {
            match super::overlays::disable_overlay(
                conn,
                options.branch_id,
                &name,
                options.force,
                &options.actor,
            ) {
                Ok(item) => {
                    removed += item.removed;
                    skipped.extend(item.skipped);
                }
                Err(error) => {
                    eprintln!("sampledata: disable overlay {name} failed: {error}");
                    return 1;
                }
            }
        }
        super::PurgeReport {
            removed,
            skipped,
            run_id: super::run_id(options.branch_id),
        }
    };
    println!(
        "disabled run {} on branch {}: removed {} sample row(s)",
        report.run_id, options.branch_id, report.removed
    );
    if report.skipped.is_empty() {
        println!("no edited or referenced rows were found");
        0
    } else {
        println!("left {} row(s) in place:", report.skipped.len());
        for item in &report.skipped {
            println!("  {item}");
        }
        println!(
            "Resolve the reference or pass --force to remove an edited row that is safe to drop."
        );
        1
    }
}

fn status(conn: &mut PgConnection, options: &Options) -> i32 {
    let report = match super::store::status(conn, options.branch_id) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("sampledata: {error}");
            return 1;
        }
    };
    match report.run {
        Some(run) => {
            println!("branch: {}", options.branch_id);
            println!("run: {}", run.id);
            println!("status: {}", run.status);
            println!("enabled_by: {}", run.enabled_by);
            if let Some(actor) = run.disabled_by {
                println!("disabled_by: {actor}");
            }
            if !run.banner.is_empty() {
                println!("banner: {}", run.banner);
            }
        }
        None => println!("branch {} has no sample run", options.branch_id),
    }
    for (module, count) in report.counts {
        println!("  {module:<12} {count} row(s)");
    }
    0
}

fn requested_overlays(options: &Options) -> Vec<String> {
    let mut names = Vec::new();
    for raw in &options.overlays {
        if raw == "all" {
            for overlay in OVERLAYS {
                if !names.iter().any(|name| name == overlay.name) {
                    names.push(overlay.name.to_string());
                }
            }
        } else if !names.contains(raw) {
            names.push(raw.clone());
        }
    }
    names
}

#[cfg(test)]
mod gateway_cli_tests {
    use super::parse;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn gateway_preview_keeps_the_requested_branch_and_stays_read_only() -> Result<(), String> {
        let branch = "11111111-1111-4111-8111-111111111111";
        let options = parse(&args(&[
            "preview", "--branch", branch, "--noconsole", "--role=gateway",
        ]))?;
        assert_eq!(options.command, "preview");
        assert_eq!(options.branch_id.to_string(), branch);
        assert!(!options.yes && !options.force);
        Ok(())
    }

    #[test]
    fn gateway_suffix_cannot_supply_a_missing_value_or_mask_an_unknown_option() {
        assert!(parse(&args(&["enable", "--actor", "--noconsole", "--role=gateway"])).is_err());
        assert!(parse(&args(&["preview", "--unknown", "--noconsole", "--role=gateway"])).is_err());
        assert!(parse(&args(&["preview", "--role=other"])).is_err());
    }
}
