use botcontracts::roles::ExecutionRole;

fn run(args: &[String]) -> Result<(), String> {
    let role = ExecutionRole::Realtime;
    botscale_pg::worker::run_http_role(role, args, || {
        botui::runtime::run(args).map_err(|error| error.to_string())
    })
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("botrealtime: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
