#[path = "last30days/group17.rs"]
mod group17;
#[path = "last30days/group18.rs"]
mod group18;
#[path = "last30days/group19.rs"]
mod group19;
#[path = "last30days/group20.rs"]
mod group20;
#[path = "last30days/group21.rs"]
mod group21;
#[path = "last30days/group22.rs"]
mod group22;

use std::env;
use std::process::ExitCode;

const USAGE: &str = "usage: last30days <topic...> | briefing | evaluate | watchlist | box-chrome-login | verify | test-device-auth";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("-h") | Some("--help") | Some("help") => {
            println!("{USAGE}");
            0
        }
        Some("briefing") => group17::briefing_main(&args[1..]),
        Some("evaluate") | Some("evaluate-search-quality") => group17::eval_main(&args[1..]),
        Some("watchlist") => group17::watchlist_main(&args[1..]),
        Some("box-chrome-login") => group17::box_chrome_login_main(&args[1..]),
        Some("test-device-auth") => group17::test_device_auth_main(),
        Some("verify") | Some("verify-v3") => group17::verify_v3_main(&args[1..]),
        _ => group17::last30days_main(&args),
    };
    ExitCode::from(code.clamp(0, 255) as u8)
}
