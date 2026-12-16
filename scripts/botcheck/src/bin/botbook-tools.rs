//! Rust ports of the BotBook tooling scripts (one subcommand per script stem).

#[path = "botbook_tools/json.rs"]
mod json;
#[path = "botbook_tools/json_format.rs"]
mod json_format;
#[path = "botbook_tools/util.rs"]
mod util;
#[path = "botbook_tools/sha256.rs"]
mod sha256;
#[path = "botbook_tools/editions_i18n.rs"]
mod editions_i18n;
#[path = "botbook_tools/dev_i18n.rs"]
mod dev_i18n;
#[path = "botbook_tools/build_editions.rs"]
mod build_editions;
#[path = "botbook_tools/editions_audit.rs"]
mod editions_audit;
#[path = "botbook_tools/guards.rs"]
mod guards;
#[path = "botbook_tools/guards_core.rs"]
mod guards_core;
#[path = "botbook_tools/guards_links.rs"]
mod guards_links;
#[path = "botbook_tools/guards_ports.rs"]
mod guards_ports;
#[path = "botbook_tools/toc.rs"]
mod toc;
#[path = "botbook_tools/toc_dev.rs"]
mod toc_dev;
#[path = "botbook_tools/toc_edition.rs"]
mod toc_edition;
#[path = "botbook_tools/redirects.rs"]
mod redirects;
#[path = "botbook_tools/merge_content.rs"]
mod merge_content;
#[path = "botbook_tools/self_extractor.rs"]
mod self_extractor;
#[path = "botbook_tools/deploy.rs"]
mod deploy;
#[path = "botbook_tools/deploy_astro.rs"]
mod deploy_astro;
#[path = "botbook_tools/screen_atlas.rs"]
mod screen_atlas;

use std::env;
use std::process;

const USAGE: &str = "usage: botbook-tools <subcommand> [args]\n\nSubcommands:\n  botbook_editions_audit\n  botbook_guards\n  build_botbook_dev_i18n\n  build_botbook_editions_i18n\n  deploy_botbook\n  deploy_botbook_astro\n  gen_botbook_dev_toc\n  gen_botbook_edition_toc\n  gen_botbook_redirects\n  merge_botbook_edition_content\n  build-self-extractor\n  gen_screen_atlas_i18n";

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(command) = args.first() else {
        eprintln!("{USAGE}");
        process::exit(2);
    };
    if command == "--help" || command == "-h" {
        println!("{USAGE}");
        process::exit(0);
    }
    let rest = &args[1..];
    let code = match command.as_str() {
        "botbook_editions_audit" => editions_audit::run(rest),
        "botbook_guards" => guards::run(rest),
        "build_botbook_dev_i18n" => dev_i18n::run(rest),
        "build_botbook_editions_i18n" => build_editions::run(rest),
        "deploy_botbook" => deploy::run_botbook(rest),
        "deploy_botbook_astro" => deploy::run_astro(rest),
        "gen_botbook_dev_toc" => toc_dev::run(rest),
        "gen_botbook_edition_toc" => toc_edition::run(rest),
        "gen_botbook_redirects" => redirects::run(rest),
        "merge_botbook_edition_content" => merge_content::run(rest),
        "build-self-extractor" => self_extractor::run(rest),
        "gen_screen_atlas_i18n" => screen_atlas::run(rest),
        other => {
            eprintln!(
                "botbook-tools: unknown subcommand {}",
                json::py_repr_str(other)
            );
            eprintln!("{USAGE}");
            process::exit(2);
        }
    };
    process::exit(code);
}
